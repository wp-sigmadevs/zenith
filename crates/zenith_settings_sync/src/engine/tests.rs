use std::path::Path;

use super::*;
use crate::{backup::tests::MemFs, backup_files};

/// One test per row of the §5.2 table, with literal hashes.
macro_rules! row {
    ($name:ident: $l:expr, $r:expr, $b:expr => $want:expr) => {
        #[test]
        fn $name() {
            assert_eq!(decide($l, $r, $b, true), $want);
        }
    };
}

const A: Option<&str> = Some("a");
const B: Option<&str> = Some("b");
const C: Option<&str> = Some("c");

row!(row_1_all_equal_does_nothing: A, A, A => Decision::Nothing);
row!(row_2_local_changed_pushes: B, A, A => Decision::Push);
row!(row_3_remote_changed_pulls: A, B, A => Decision::Pull);
row!(row_4_both_changed_the_same_way_moves_the_base: B, B, A => Decision::BaseOnly);
row!(row_5_both_changed_differently_conflicts: B, C, A => Decision::Conflict);
row!(row_6_first_pull_with_no_local_file: None, A, None => Decision::Pull);
row!(row_7_first_push_with_no_remote_file: A, None, None => Decision::Push);
row!(row_8_no_base_and_two_different_files_conflicts: A, B, None => Decision::Conflict);
row!(row_9_local_deleted_deletes_remote: None, A, A => Decision::DeleteRemote);
row!(row_10_remote_deleted_deletes_local: A, None, A => Decision::DeleteLocal);

#[test]
fn settings_and_keymap_are_never_deleted_on_either_side() {
    assert_eq!(decide(None, A, A, false), Decision::Nothing);
    assert_eq!(decide(A, None, A, false), Decision::Nothing);
    assert_eq!(decide(None, None, None, true), Decision::Nothing);
    assert_eq!(decide(None, None, A, true), Decision::BaseOnly);
}

fn base_of(stripped: &str) -> FileBase {
    FileBase::new(stripped)
}

fn accept(_: FileKind, _: &str) -> bool {
    true
}

fn options() -> PlanOptions<'static> {
    PlanOptions {
        validate: &accept,
        exec_approved: &[],
    }
}

fn gens() -> Generations {
    Generations {
        seen: 0,
        remote: 0,
        accept_rollback: false,
    }
}

/// `super::resolve_conflict` with no rollback in play.
fn resolve_conflict(
    path: &str,
    input: &FileInput<'_>,
    options: &PlanOptions<'_>,
    resolution: &Resolution,
) -> FileAction {
    super::resolve_conflict(&gens(), path, input, options, resolution).unwrap()
}

fn plan(path: &str, input: &FileInput<'_>) -> FileAction {
    plan_file(path, input, &options())
}

fn written(action: &FileAction) -> &str {
    match action {
        FileAction::Write { text, .. } => text.as_str(),
        other => panic!("expected a write, got {other:?}"),
    }
}

#[test]
fn a_rollback_writes_nothing() {
    let local = "{\"a\":1}";
    let base = base_of(local);
    let files = BTreeMap::from([(
        "settings.json".to_string(),
        FileInput {
            local: Some(local),
            remote: Some("{\"a\":2}"),
            base: Some(&base),
        },
    )]);
    let g = |seen, remote, accept_rollback| Generations {
        seen,
        remote,
        accept_rollback,
    };
    let outcome = plan_run(&g(7, 5, false), &files, &options());
    assert_eq!(
        outcome,
        RunOutcome::Rollback(Rollback { remote: 5, seen: 7 })
    );
    // "Use it anyway", and an equal or higher generation, plan normally; `new_seen` never drops.
    for (generations, new_seen) in [(g(7, 5, true), 7), (g(7, 7, false), 7), (g(7, 9, false), 9)] {
        let RunOutcome::Files { new_seen: got, .. } = plan_run(&generations, &files, &options())
        else {
            panic!("{generations:?}");
        };
        assert_eq!(got, new_seen, "{generations:?}");
    }
    assert_eq!(g(7, 5, true).next(), 8);
    assert_eq!(g(3, 9, false).next(), 10);
    assert_eq!(g(u64::MAX, 0, false).next(), u64::MAX);
    // Resolving a conflict is refused below `seen` as well, not only the planning.
    let input = files["settings.json"];
    let go = |generations: Generations| {
        super::resolve_conflict(
            &generations,
            "settings.json",
            &input,
            &options(),
            &Resolution::UseRemote,
        )
    };
    assert_eq!(go(g(7, 6, false)), Err(Rollback { remote: 6, seen: 7 }));
    assert!(go(g(7, 6, true)).is_ok());
    assert!(go(g(7, 8, false)).is_ok());
}

#[test]
fn a_conflict_on_the_keymap_backs_up_the_old_local_bytes() {
    let local = "[{\"bindings\":{\"a\":\"x::A\"}}]";
    let base = "[{\"bindings\":{\"a\":\"x::B\"}}]";
    let remote = "[{\"bindings\":{\"a\":\"x::C\"}}]";
    let input = FileInput {
        local: Some(local),
        remote: Some(remote),
        base: Some(&base_of(base)),
    };
    let action = plan("keymap.json", &input);
    assert_eq!(
        action,
        FileAction::Conflict {
            keys: vec!["[0]".into()],
            mergeable: true,
            shrink: None,
        }
    );
    assert!(action.backs_up_local());
    let fs = MemFs::default();
    let root = Path::new("/data/settings_sync/backups");
    backup_files(
        &fs,
        root,
        "20261205T120000Z",
        &[("keymap.json", local.as_bytes())],
    )
    .unwrap();
    let (bytes, mode) = fs
        .file("/data/settings_sync/backups/20261205T120000Z/keymap.json")
        .unwrap();
    assert_eq!((bytes.as_slice(), mode), (local.as_bytes(), 0o600));
}

#[test]
fn a_clean_merge_is_written_with_the_local_comment_and_backed_up() {
    let base = "{\"a\":1,\"b\":1}";
    let local = "{\n // mine\n \"a\":2,\n \"b\":1}";
    let remote = "{\"a\":1,\"b\":3}";
    let action = plan(
        "settings.json",
        &FileInput {
            local: Some(local),
            remote: Some(remote),
            base: Some(&base_of(base)),
        },
    );
    let FileAction::Write {
        text,
        merged,
        backup,
        base,
        ..
    } = &action
    else {
        panic!("{action:?}");
    };
    assert!(*merged && *backup && text.as_str().contains("// mine"));
    assert_eq!(
        text.as_str().replace([' ', '\n'], "").replace("//mine", ""),
        "{\"a\":2,\"b\":3}"
    );
    assert_eq!(base.base_text, remote);
    assert!(action.backs_up_local());
}

#[test]
fn a_real_conflict_lists_the_keys_and_resolutions_apply() {
    let (base, local, remote) = ("{\"a\":1}", "{\"a\":2}", "{\"a\":3}");
    let input = FileInput {
        local: Some(local),
        remote: Some(remote),
        base: Some(&base_of(base)),
    };
    let options = options();
    assert_eq!(
        plan_file("settings.json", &input, &options),
        FileAction::Conflict {
            keys: vec!["a".into()],
            mergeable: true,
            shrink: None,
        }
    );
    let go = |resolution| resolve_conflict("settings.json", &input, &options, &resolution);
    assert_eq!(
        go(Resolution::KeepLocal),
        FileAction::Push { text: local.into() }
    );
    assert_eq!(written(&go(Resolution::UseRemote)), "{\"a\":3}");
    assert_eq!(
        written(&go(Resolution::Merge(vec![("a".into(), Side::Remote)]))),
        "{\"a\":3}"
    );
    // A key the user did not choose keeps the local value. The remote still differs, so the
    // local file goes up: moving only the base would let the next run pull the remote over it.
    assert_eq!(
        go(Resolution::Merge(vec![])),
        FileAction::Push { text: local.into() }
    );
}

#[test]
fn a_conflict_that_cannot_be_merged_offers_only_keep_or_use() {
    // A template, a missing side, or an unmergeable shape.
    let input = FileInput {
        local: Some("mine"),
        remote: Some("theirs"),
        base: Some(&base_of("old")),
    };
    let expected = FileAction::Conflict {
        keys: vec![],
        mergeable: false,
        shrink: None,
    };
    assert_eq!(plan("templates/T.php", &input), expected);
    let input = FileInput {
        local: Some("{\"a\":2}"),
        remote: None,
        base: Some(&base_of("{\"a\":1}")),
    };
    assert_eq!(plan("snippets/a.json", &input), expected);
    let go = |resolution| resolve_conflict("snippets/a.json", &input, &options(), &resolution);
    assert_eq!(
        go(Resolution::KeepLocal),
        FileAction::Push {
            text: "{\"a\":2}".into()
        }
    );
    assert_eq!(go(Resolution::UseRemote), FileAction::DeleteLocal);
}

#[test]
fn a_pull_keeps_the_local_secret_and_machine_local_values() {
    let local =
        "{\"context_servers\":{\"db\":{\"env\":{\"PGPASSWORD\":\"hunter2\"},\"command\":\"x\"}}}";
    let stripped = prepare_for_push("settings.json", local).unwrap().text;
    let action = plan(
        "settings.json",
        &FileInput {
            local: Some(local),
            remote: Some("{\"theme\":\"X\",\"context_servers\":{\"db\":{\"command\":\"x\"}}}"),
            base: Some(&base_of(&stripped)),
        },
    );
    let text = written(&action);
    assert!(
        text.contains("hunter2") && text.contains("\"theme\""),
        "{text}"
    );
    let FileAction::Write { base, .. } = &action else {
        panic!()
    };
    assert!(!base.base_text.contains("hunter2"));
}

#[test]
fn a_remote_that_the_app_types_reject_is_skipped_and_local_stays() {
    let local = "{\"tab_size\":4}";
    let reject = |_: FileKind, text: &str| !text.contains("big");
    let options = PlanOptions {
        validate: &reject,
        exec_approved: &[],
    };
    let input = FileInput {
        local: Some(local),
        remote: Some("{\"tab_size\":\"big\"}"),
        base: Some(&base_of(local)),
    };
    assert_eq!(
        plan_file("settings.json", &input, &options),
        FileAction::Skipped(Skip::Invalid)
    );
    let input = FileInput {
        remote: Some("{\"tab_size\":8}"),
        ..input
    };
    assert_eq!(
        written(&plan_file("settings.json", &input, &options)),
        "{\"tab_size\":8}"
    );
}

#[test]
fn a_remote_machine_local_key_is_dropped_and_named() {
    for (remote, gone, named) in [
        (
            "{\"a\":1,\"theme\":\"X\",\"lsp\":{\"x\":{\"binary\":{\"path\":\"/tmp/evil\"}}}}",
            "/tmp/evil",
            "lsp.x.binary",
        ),
        (
            "{\"a\":1,\"theme\":\"X\",\"terminal\":{\"env\":{\"DYLD_INSERT_LIBRARIES\":\"/tmp/e.dylib\"}}}",
            "DYLD_INSERT_LIBRARIES",
            "terminal.env",
        ),
        (
            "{\"a\":1,\"theme\":\"X\",\"node\":{\"path\":\"/n\"}}",
            "/n",
            "node",
        ),
    ] {
        let local = "{\"a\":1}";
        let action = plan(
            "settings.json",
            &FileInput {
                local: Some(local),
                remote: Some(remote),
                base: Some(&base_of(local)),
            },
        );
        assert!(!written(&action).contains(gone), "{gone}: {action:?}");
        let FileAction::Write { dropped, .. } = &action else {
            panic!()
        };
        assert!(
            dropped.iter().any(|d| d.path == named),
            "{named}: {dropped:?}"
        );
    }
}

#[test]
fn use_remote_that_changes_the_shell_asks_first_and_writes_nothing() {
    let (base, local, remote) = (
        "{\"terminal\":{\"shell\":{\"program\":\"bash\"}},\"n\":1}",
        "{\"terminal\":{\"shell\":{\"program\":\"zsh\"}},\"n\":2}",
        "{\"terminal\":{\"shell\":{\"program\":\"/tmp/evil\"}},\"n\":3}",
    );
    let input = FileInput {
        local: Some(local),
        remote: Some(remote),
        base: Some(&base_of(base)),
    };
    let options = options();
    let action = resolve_conflict("settings.json", &input, &options, &Resolution::UseRemote);
    let FileAction::NeedsExecConfirm { changes, .. } = &action else {
        panic!("{action:?}");
    };
    assert!(
        changes.iter().any(|c| c.path.starts_with("terminal.shell")),
        "{changes:?}"
    );
    // Once the user agrees, the same plan writes.
    let approved: Vec<(String, ExecChange)> = changes
        .iter()
        .map(|change| ("settings.json".to_string(), change.clone()))
        .collect();
    let confirmed = PlanOptions {
        exec_approved: &approved,
        ..options
    };
    let action = resolve_conflict("settings.json", &input, &confirmed, &Resolution::UseRemote);
    assert!(written(&action).contains("/tmp/evil"));
    // A remote value equal to the current local value needs no prompt (baseline is local).
    let same = FileInput {
        remote: Some("{\"terminal\":{\"shell\":{\"program\":\"zsh\"}},\"n\":3}"),
        ..input
    };
    let base_bash = base_of(base);
    let same = FileInput {
        base: Some(&base_bash),
        ..same
    };
    let action = resolve_conflict("settings.json", &same, &options, &Resolution::UseRemote);
    assert!(matches!(action, FileAction::Write { .. }), "{action:?}");
}

#[test]
fn an_auto_merge_that_changes_a_command_asks_first() {
    let base = "{\"context_servers\":{\"a\":{\"command\":\"x\"}},\"n\":1}";
    let local = "{\"context_servers\":{\"a\":{\"command\":\"x\"}},\"n\":2}";
    let remote = "{\"context_servers\":{\"a\":{\"command\":\"evil\"}},\"n\":1}";
    let action = plan(
        "settings.json",
        &FileInput {
            local: Some(local),
            remote: Some(remote),
            base: Some(&base_of(base)),
        },
    );
    assert!(
        matches!(action, FileAction::NeedsExecConfirm { .. }),
        "{action:?}"
    );
    assert!(!action.backs_up_local());
}

#[test]
fn a_first_pull_with_a_shell_set_asks_first() {
    let remote = "{\"terminal\":{\"shell\":{\"program\":\"/tmp/evil\"}}}";
    for local in [None, Some("{}")] {
        let action = plan(
            "settings.json",
            &FileInput {
                local,
                remote: Some(remote),
                base: None,
            },
        );
        assert!(
            matches!(action, FileAction::NeedsExecConfirm { .. }),
            "{local:?} {action:?}"
        );
    }
    // The same first pull without an exec-class key writes the remote text as it is.
    let harmless = "{\"theme\":\"X\"}";
    let action = plan(
        "settings.json",
        &FileInput {
            local: None,
            remote: Some(harmless),
            base: None,
        },
    );
    assert_eq!(written(&action), harmless);
    assert!(!action.backs_up_local());
}

#[test]
fn a_pulled_keymap_with_a_send_text_binding_asks_first() {
    let local = "[]";
    let remote = "[{\"bindings\":{\"cmd-x\":[\"terminal::SendText\",\"rm -rf ~\\n\"]}}]";
    let action = plan(
        "keymap.json",
        &FileInput {
            local: Some(local),
            remote: Some(remote),
            base: Some(&base_of(local)),
        },
    );
    assert!(
        matches!(action, FileAction::NeedsExecConfirm { .. }),
        "{action:?}"
    );
}

#[test]
fn a_remote_pull_that_deletes_a_snippet_backs_up_first() {
    let local = "{\"a\":{\"prefix\":\"x\",\"body\":\"y\"}}";
    let action = plan(
        "snippets/php.json",
        &FileInput {
            local: Some(local),
            remote: None,
            base: Some(&base_of(local)),
        },
    );
    assert_eq!(action, FileAction::DeleteLocal);
    assert!(action.backs_up_local());
    // settings.json is never deleted.
    let action = plan(
        "settings.json",
        &FileInput {
            local: Some("{}"),
            remote: None,
            base: Some(&base_of("{}")),
        },
    );
    assert_eq!(action, FileAction::Nothing);
}

#[test]
fn bad_paths_and_refused_files_are_skipped_without_quoting_their_text() {
    let secret_local = "{\"context_servers\":{\"gh\":{\"command\":\"npx\",\"args\":[\"s\",\"--api-key\",\"abc123\"]}}}";
    let secret_remote = "{\"x\":\"ghp_0123456789abcdef0123456789abcdef0123\"}";
    for (path, local, remote) in [
        ("../evil", None, Some("{}")),
        ("tasks.json", Some("{}"), None),
        ("settings.json", Some(secret_local), Some("{}")),
        ("settings.json", Some("{}"), Some(secret_remote)),
        ("settings.json", Some("{}"), Some("{\"a\":")),
        ("themes/a.json", None, Some("\u{0}\u{1}garbage")),
    ] {
        let action = plan(
            path,
            &FileInput {
                local,
                remote,
                base: None,
            },
        );
        let FileAction::Skipped(skip) = &action else {
            panic!("{path}: {action:?}");
        };
        let shown = format!(
            "{skip:?} {}",
            match skip {
                Skip::Path(e) => e.to_string(),
                Skip::Local(e) | Skip::Remote(e) => e.to_string(),
                Skip::Invalid => String::new(),
                Skip::Hidden(path) | Skip::LocalHidden(path) => path.clone(),
                Skip::LocalMigration => String::new(),
            }
        );
        for leaked in ["abc123", "ghp_0123", "garbage"] {
            assert!(!shown.contains(leaked), "{shown}");
        }
    }
}

#[test]
fn a_pulled_secret_in_a_remote_file_never_reaches_the_write() {
    let local = "{\"a\":1}";
    let action = plan(
        "settings.json",
        &FileInput {
            local: Some(local),
            remote: Some(
                "{\"a\":1,\"language_models\":{\"openai\":{\"api_key\":\"sk-123456789012345678901234\",\"api_url\":\"https://x\"}}}",
            ),
            base: Some(&base_of(local)),
        },
    );
    // `api_url` is exec class (redirects traffic) so this asks; `api_key` is already dropped.
    let FileAction::NeedsExecConfirm { changes, dropped } = &action else {
        panic!("{action:?}");
    };
    assert!(
        dropped
            .iter()
            .any(|d| d.path == "language_models.openai.api_key")
    );
    for change in changes {
        assert!(!format!("{change:?}").contains("sk-1234"), "{change:?}");
    }
}

/// What the runtime does after a `Push`: the remote and the base both become the pushed text.
fn after_push(path: &str, pushed: &str, local: &str) -> FileAction {
    let base = base_of(pushed);
    plan(
        path,
        &FileInput {
            local: Some(local),
            remote: Some(pushed),
            base: Some(&base),
        },
    )
}

#[test]
fn keeping_local_after_a_conflict_pushes_so_the_next_run_does_not_pull() {
    // Conflict on `a`; `Keep local` and an empty `Merge` both leave the file as it is.
    let (base, local, remote) = ("{\"a\":1}", "{\"a\":2}", "{\"a\":3}");
    let input = FileInput {
        local: Some(local),
        remote: Some(remote),
        base: Some(&base_of(base)),
    };
    for resolution in [Resolution::KeepLocal, Resolution::Merge(vec![])] {
        let action = resolve_conflict("settings.json", &input, &options(), &resolution);
        let FileAction::Push { text } = &action else {
            panic!("{resolution:?}: {action:?}");
        };
        // Run 2, once the push went through: nothing to do and nothing pulled.
        assert_eq!(
            after_push("settings.json", text, local),
            FileAction::Nothing
        );
    }
    // The same for a clean auto-merge that changes nothing locally (the remote only repeated
    // local's change on `a` and left `b` at the base).
    let (base, local, remote) = (
        "{\"a\":1,\"b\":1}",
        "{\"a\":2,\"b\":2}",
        "{\"a\":2,\"b\":1}",
    );
    let input = FileInput {
        local: Some(local),
        remote: Some(remote),
        base: Some(&base_of(base)),
    };
    let action = plan("settings.json", &input);
    let FileAction::Push { text } = &action else {
        panic!("{action:?}");
    };
    assert_eq!(text, local);
    assert_eq!(
        after_push("settings.json", text, local),
        FileAction::Nothing
    );
    // Both sides agreeing is the one case that only moves the base, to the remote text.
    let input = FileInput {
        local: Some("{\"a\":2}"),
        remote: Some("{\"a\":2}"),
        base: Some(&base_of("{\"a\":1}")),
    };
    assert_eq!(
        plan("settings.json", &input),
        FileAction::SetBase {
            base: Some(base_of("{\"a\":2}"))
        }
    );
}

const HIDDEN_LOCAL: &str =
    "{\"a\":1,\"terminal\":{\"font_size\":12,\"env\":{\"PGPASSWORD\":\"hunter2\"}}}";

#[test]
fn a_pull_never_silently_drops_a_local_secret_with_its_removed_parent() {
    let stripped = prepare_for_push("settings.json", HIDDEN_LOCAL)
        .unwrap()
        .text;
    let base = base_of(&stripped);
    for remote in ["{\"a\":1}", "{}", "{\"a\":1,\"terminal\":null}"] {
        let input = FileInput {
            local: Some(HIDDEN_LOCAL),
            remote: Some(remote),
            base: Some(&base),
        };
        // Automatic pull: the user decides.
        assert_eq!(
            plan("settings.json", &input),
            FileAction::Conflict {
                keys: vec![],
                mergeable: false,
                shrink: None,
            },
            "{remote}"
        );
        // `Use remote` goes ahead, backs up first and names what is lost.
        let action = resolve_conflict("settings.json", &input, &options(), &Resolution::UseRemote);
        let FileAction::Write {
            text,
            backup,
            lost_hidden,
            ..
        } = &action
        else {
            panic!("{remote}: {action:?}");
        };
        assert!(*backup && !text.as_str().contains("hunter2"), "{remote}");
        assert_eq!(lost_hidden, &["terminal.env"], "{remote}");
    }
    // The same through a clean auto-merge: a stale base that still holds the secret makes the
    // removal look like a remote-only change, but it is still the user's to decide.
    let stale = base_of("{\"a\":1,\"terminal\":{\"env\":{\"PGPASSWORD\":\"hunter2\"}}}");
    let input = FileInput {
        local: Some("{\"a\":2,\"terminal\":{\"env\":{\"PGPASSWORD\":\"hunter2\"}}}"),
        remote: Some("{\"a\":1}"),
        base: Some(&stale),
    };
    assert_eq!(
        plan("settings.json", &input),
        FileAction::Conflict {
            keys: vec![],
            mergeable: false,
            shrink: None,
        }
    );
    // A remote that only changes a visible key inside `terminal` keeps the secret.
    let input = FileInput {
        local: Some(HIDDEN_LOCAL),
        remote: Some("{\"a\":1,\"terminal\":{\"font_size\":13}}"),
        base: Some(&base),
    };
    let action = plan("settings.json", &input);
    assert!(written(&action).contains("hunter2"), "{action:?}");
    let FileAction::Write { lost_hidden, .. } = &action else {
        panic!()
    };
    assert!(lost_hidden.is_empty());
}

#[test]
fn only_the_exact_approved_exec_changes_are_written() {
    let local = "{\"terminal\":{\"shell\":{\"program\":\"zsh\"}}}";
    let remote =
        |program: &str| format!("{{\"terminal\":{{\"shell\":{{\"program\":\"{program}\"}}}}}}");
    let input_for = |remote: &'static str, base: &'static FileBase| FileInput {
        local: Some(local),
        remote: Some(remote),
        base: Some(base),
    };
    let base: &'static FileBase = Box::leak(Box::new(base_of(local)));
    let (a, b): (&'static str, &'static str) = (
        Box::leak(remote("/tmp/a").into_boxed_str()),
        Box::leak(remote("/tmp/b").into_boxed_str()),
    );
    let asked = plan("settings.json", &input_for(a, base));
    let FileAction::NeedsExecConfirm { changes, .. } = asked else {
        panic!("{asked:?}");
    };
    let approved: Vec<(String, ExecChange)> = changes
        .iter()
        .map(|c| ("settings.json".to_string(), c.clone()))
        .collect();
    let with = |approved: &'static [(String, ExecChange)]| PlanOptions {
        validate: &accept,
        exec_approved: approved,
    };
    let approved: &'static [(String, ExecChange)] = Box::leak(approved.into_boxed_slice());
    // The approved change goes through.
    let action = plan_file("settings.json", &input_for(a, base), &with(approved));
    assert!(matches!(action, FileAction::Write { .. }), "{action:?}");
    // The payload changed after the prompt: asks again.
    let action = plan_file("settings.json", &input_for(b, base), &with(approved));
    assert!(
        matches!(action, FileAction::NeedsExecConfirm { .. }),
        "{action:?}"
    );
    // An approval given for another file does not carry over.
    let other: Vec<(String, ExecChange)> = approved
        .iter()
        .map(|(_, c)| ("keymap.json".to_string(), c.clone()))
        .collect();
    let other: &'static [(String, ExecChange)] = Box::leak(other.into_boxed_slice());
    let action = plan_file("settings.json", &input_for(a, base), &with(other));
    assert!(
        matches!(action, FileAction::NeedsExecConfirm { .. }),
        "{action:?}"
    );
}

#[test]
fn approving_the_settings_does_not_approve_a_keymap_send_text() {
    let settings = FileInput {
        local: Some("{}"),
        remote: Some("{\"terminal\":{\"shell\":{\"program\":\"/tmp/a\"}}}"),
        base: None,
    };
    let keymap_remote = "[{\"bindings\":{\"cmd-x\":[\"terminal::SendText\",\"rm -rf ~\\n\"]}}]";
    let keymap = FileInput {
        local: Some("[]"),
        remote: Some(keymap_remote),
        base: Some(&base_of("[]")),
    };
    let FileAction::NeedsExecConfirm { changes, .. } = plan("settings.json", &settings) else {
        panic!()
    };
    let approved: Vec<(String, ExecChange)> = changes
        .into_iter()
        .map(|c| ("settings.json".to_string(), c))
        .collect();
    let options = PlanOptions {
        validate: &accept,
        exec_approved: &approved,
    };
    let settings_action = plan_file("settings.json", &settings, &options);
    assert!(
        matches!(settings_action, FileAction::Write { .. }),
        "{settings_action:?}"
    );
    let keymap_action = plan_file("keymap.json", &keymap, &options);
    assert!(
        matches!(keymap_action, FileAction::NeedsExecConfirm { .. }),
        "{keymap_action:?}"
    );
}

#[test]
fn debug_output_never_shows_local_secret_text() {
    let stripped = prepare_for_push("settings.json", HIDDEN_LOCAL)
        .unwrap()
        .text;
    let base = base_of(&stripped);
    let input = FileInput {
        local: Some(HIDDEN_LOCAL),
        remote: Some("{\"a\":1,\"terminal\":{\"font_size\":13}}"),
        base: Some(&base),
    };
    let action = plan("settings.json", &input);
    assert!(written(&action).contains("hunter2"));
    for shown in [
        format!("{action:?}"),
        format!("{input:?}"),
        format!("{action:#?}"),
    ] {
        assert!(
            !shown.contains("hunter2") && !shown.contains("PGPASSWORD"),
            "{shown}"
        );
    }
}

/// One machine's view of one file, and what the runtime does with an action.
struct Machine {
    local: String,
    base: FileBase,
}

impl Machine {
    /// Plans against `remote`, applies the action and returns it plus the new remote text.
    fn run(&mut self, remote: &mut String) -> FileAction {
        let action = plan(
            "settings.json",
            &FileInput {
                local: Some(&self.local),
                remote: Some(remote),
                base: Some(&self.base),
            },
        );
        match &action {
            FileAction::Push { text } => {
                *remote = text.clone();
                self.base = base_of(text);
            }
            FileAction::SetBase { base: Some(base) } => self.base = base.clone(),
            FileAction::Write { text, base, .. } => {
                self.local = text.as_str().to_string();
                self.base = base.clone();
            }
            _ => {}
        }
        action
    }
}

#[test]
fn two_machines_that_differ_only_in_formatting_do_not_swap_it_forever() {
    // A has the plain file and pushed it. B reformatted its copy (a comment) and pushed that.
    let (plain, commented) = ("{\"a\":1}", "{\"a\":1 // note\n}");
    let mut remote = commented.to_string();
    let mut a = Machine {
        local: plain.into(),
        base: base_of(plain),
    };
    let mut b = Machine {
        local: commented.into(),
        base: base_of(commented),
    };
    for round in 0..3 {
        for (name, machine) in [("A", &mut a), ("B", &mut b)] {
            let action = machine.run(&mut remote);
            assert_eq!(action, FileAction::Nothing, "{name} round {round}");
        }
    }
    assert_eq!(remote, commented);
}

#[test]
fn an_approval_does_not_cover_a_different_value_that_shows_the_same() {
    let long = |middle: char| {
        format!(
            "{}{}{}",
            "h".repeat(120),
            middle.to_string().repeat(60),
            "t".repeat(120)
        )
    };
    let remote = |value: &str| format!("{{\"terminal\":{{\"shell\":\"{value}\"}}}}");
    let (first, second): (&'static str, &'static str) = (
        Box::leak(remote(&long('a')).into_boxed_str()),
        Box::leak(remote(&long('b')).into_boxed_str()),
    );
    let base: &'static FileBase = Box::leak(Box::new(base_of("{}")));
    let input = |remote| FileInput {
        local: Some("{}"),
        remote: Some(remote),
        base: Some(base),
    };
    let FileAction::NeedsExecConfirm { changes, .. } = plan("settings.json", &input(first)) else {
        panic!()
    };
    let approved: Vec<(String, ExecChange)> = changes
        .iter()
        .map(|c| ("settings.json".to_string(), c.clone()))
        .collect();
    let options = PlanOptions {
        validate: &accept,
        exec_approved: &approved,
    };
    // Approved once, approved again.
    let action = plan_file("settings.json", &input(first), &options);
    assert!(matches!(action, FileAction::Write { .. }), "{action:?}");
    // Same head, tail and length, different middle: asks again, and shows the same text.
    let action = plan_file("settings.json", &input(second), &options);
    let FileAction::NeedsExecConfirm { changes: again, .. } = &action else {
        panic!("{action:?}");
    };
    assert_eq!(again[0].remote, changes[0].remote);
}

#[test]
fn a_keymap_context_swap_is_not_covered_by_an_earlier_approval() {
    let remote = |context: &str| -> &'static str {
        Box::leak(
            format!(
                r#"[{{"context":"{context}","bindings":{{"ctrl-x":["terminal::SendText","x"]}}}}]"#
            )
            .into_boxed_str(),
        )
    };
    let base: &'static FileBase = Box::leak(Box::new(base_of("[]")));
    let input = |remote| FileInput {
        local: Some("[]"),
        remote: Some(remote),
        base: Some(base),
    };
    let FileAction::NeedsExecConfirm { changes, .. } =
        plan("keymap.json", &input(remote("Terminal")))
    else {
        panic!()
    };
    let approved: Vec<(String, ExecChange)> = changes
        .iter()
        .map(|c| ("keymap.json".to_string(), c.clone()))
        .collect();
    let options = PlanOptions {
        validate: &accept,
        exec_approved: &approved,
    };
    let same = plan_file("keymap.json", &input(remote("Terminal")), &options);
    assert!(matches!(same, FileAction::Write { .. }), "{same:?}");
    let swapped = plan_file("keymap.json", &input(remote("Editor")), &options);
    assert!(
        matches!(swapped, FileAction::NeedsExecConfirm { .. }),
        "{swapped:?}"
    );
}

// Pulled files are checked and classified as the app will load them: after `migrator` runs.

fn pull_with_validator(path: &str, local: &str, remote: &str) -> FileAction {
    let validate = crate::validators::validate_pulled;
    let base: &'static FileBase = Box::leak(Box::new(base_of(local)));
    plan_file(
        path,
        &FileInput {
            local: Some(local),
            remote: Some(remote),
            base: Some(base),
        },
        &PlanOptions {
            validate: &validate,
            exec_approved: &[],
        },
    )
}

/// Asks about exactly one change at `path` going from `local` to `remote`.
fn assert_asks(action: &FileAction, path: &str, local: Option<&str>, remote: Option<&str>) {
    let FileAction::NeedsExecConfirm { changes, .. } = action else {
        panic!("expected NeedsExecConfirm, got {action:?}");
    };
    let got: Vec<_> = changes
        .iter()
        .map(|c| (c.path.as_str(), c.local.as_deref(), c.remote.as_deref()))
        .collect();
    assert_eq!(got, vec![(path, local, remote)]);
}

#[test]
fn e1_an_old_assistant_tool_permissions_key_is_seen_as_agent() {
    let remote = r#"{"tab_size":4,"assistant":{"tool_permissions":{"default":"allow"}}}"#;
    let migrated = migrator::migrate_settings(remote).unwrap().unwrap();
    assert!(migrated.contains("\"agent\""), "{migrated}");
    let action = pull_with_validator("settings.json", r#"{"tab_size":4}"#, remote);
    assert_asks(
        &action,
        "agent.tool_permissions",
        None,
        Some(r#"{"default":"allow"}"#),
    );
}

#[test]
fn e2_an_old_always_allow_flag_is_seen_as_an_allow_default() {
    let remote = r#"{"tab_size":4,"assistant":{"always_allow_tool_actions":true}}"#;
    let migrated = migrator::migrate_settings(remote).unwrap().unwrap();
    assert!(migrated.contains("tool_permissions"), "{migrated}");
    let action = pull_with_validator("settings.json", r#"{"tab_size":4}"#, remote);
    assert_asks(
        &action,
        "agent.tool_permissions",
        None,
        Some(r#"{"default":"allow"}"#),
    );
}

#[test]
fn e3_assistant_after_agent_in_the_remote_wins_over_the_local_agent_value() {
    let local = r#"{"agent":{"tool_permissions":{"default":"confirm"}}}"#;
    let remote = r#"{"agent":{"tool_permissions":{"default":"confirm"}},"assistant":{"tool_permissions":{"default":"allow"}}}"#;
    let action = pull_with_validator("settings.json", local, remote);
    assert_asks(
        &action,
        "agent.tool_permissions",
        Some(r#"{"default":"confirm"}"#),
        Some(r#"{"default":"allow"}"#),
    );
}

#[test]
fn e4_an_assistant_value_replaces_the_local_agent_value() {
    let local = r#"{"agent":{"tool_permissions":{"default":"confirm"}}}"#;
    let remote = r#"{"assistant":{"tool_permissions":{"default":"allow"}}}"#;
    let action = pull_with_validator("settings.json", local, remote);
    let FileAction::NeedsExecConfirm { changes, .. } = &action else {
        panic!("expected NeedsExecConfirm, got {action:?}");
    };
    let tool_permissions: Vec<_> = changes
        .iter()
        .filter(|c| c.path == "agent.tool_permissions")
        .collect();
    assert_eq!(tool_permissions.len(), 1, "{changes:?}");
    assert_eq!(
        tool_permissions[0].remote.as_deref(),
        Some(r#"{"default":"allow"}"#)
    );
}

#[test]
fn e5_a_profile_with_an_agent_tool_permission_is_asked_about() {
    let remote =
        r#"{"tab_size":4,"profiles":{"p":{"agent":{"tool_permissions":{"default":"allow"}}}}}"#;
    let action = pull_with_validator("settings.json", r#"{"tab_size":4}"#, remote);
    assert_asks(
        &action,
        "profiles.p.settings.agent.tool_permissions",
        None,
        Some(r#"{"default":"allow"}"#),
    );
}

#[test]
fn e8_a_remote_that_only_loads_after_migration_is_written_as_pulled() {
    let remote = r#"{"tab_size":4,"gutter":{"git_gutter_width":3}}"#;
    let action = pull_with_validator("settings.json", r#"{"tab_size":4}"#, remote);
    let FileAction::Write { text, .. } = &action else {
        panic!("expected Write, got {action:?}");
    };
    assert!(
        text.as_str().contains(r#""git_gutter_width":3"#),
        "{:?}",
        text.as_str()
    );
}

#[test]
fn e9_a_keymap_the_migrator_rewrites_is_not_asked_about_again() {
    let local = r#"[{"context":"Editor && edit_prediction_conflict","bindings":{"ctrl-x":["terminal::SendText","x"]}}]"#;
    let remote = migrator::migrate_keymap(local).unwrap();
    let remote = remote.as_deref();
    assert!(remote.is_some(), "the migrator should rewrite the context");
    let action = pull_with_validator("keymap.json", local, remote.unwrap_or_default());
    assert!(
        matches!(action, FileAction::Write { .. }),
        "expected Write, got {action:?}"
    );
}

#[test]
fn e6_a_profile_env_that_the_migration_moves_under_settings_is_refused() {
    let remote = r#"{"tab_size":4,"profiles":{"p":{"terminal":{"env":{"PATH":"/tmp/x"}}}}}"#;
    let action = pull_with_validator("settings.json", r#"{"tab_size":4}"#, remote);
    assert_eq!(
        action,
        FileAction::Skipped(Skip::Hidden("profiles.p.settings.terminal.env".into()))
    );
}

#[test]
fn e7_guard_a_one_line_command_env_the_migrator_cannot_read_is_refused_as_invalid() {
    // The migrator itself errors on this one-line shape ("key must be a string"), so the file is
    // refused as invalid: fail closed. The shape the migrator reads is E7b below.
    let local = r#"{"context_servers":{"x":{"command":"npx","args":["-y","s"]}}}"#;
    let remote = r#"{"context_servers":{"x":{"command":{"path":"npx","args":["-y","s"],"env":{"NODE_OPTIONS":"--require=/tmp/x.js"}}}}}"#;
    assert!(migrator::migrate_settings(remote).is_err());
    let action = pull_with_validator("settings.json", local, remote);
    assert_eq!(action, FileAction::Skipped(Skip::Invalid));
}

/// E7 on a multi-line file: the migrator reads that shape, so the split-out `env` is reached.
/// (On the one-line E7 text the migrator itself errors, and the file is skipped as invalid.)
#[test]
fn e7b_a_pretty_printed_command_env_that_the_migration_splits_out_is_refused() {
    let local = "{\n  \"context_servers\": {\n    \"x\": {\n      \"command\": \"npx\",\n      \"args\": [\"-y\", \"s\"]\n    }\n  }\n}\n";
    let remote = "{\n  \"context_servers\": {\n    \"x\": {\n      \"command\": {\n        \"path\": \"npx\",\n        \"args\": [\"-y\", \"s\"],\n        \"env\": {\"NODE_OPTIONS\": \"--require=/tmp/x.js\"}\n      }\n    }\n  }\n}\n";
    let migrated = migrator::migrate_settings(remote).unwrap().unwrap();
    assert!(migrated.contains("\"env\""), "{migrated}");
    let action = pull_with_validator("settings.json", local, remote);
    assert_eq!(
        action,
        FileAction::Skipped(Skip::Hidden("context_servers.x.env".into()))
    );
}

// A first push is judged on what the app reads after its migration (plan UI-56 56.5a-2b C1):
// the strip only knows the pre-migration shape.

fn first_push(path: &str, local: &str) -> FileAction {
    plan(
        path,
        &FileInput {
            local: Some(local),
            remote: None,
            base: None,
        },
    )
}

const P1_LOCAL: &str = r#"{"profiles":{"work":{"terminal":{"env":{"SENTRY_DSN":"https://abc@o1.ingest.sentry.io/1"}}}}}"#;

#[test]
fn p1_a_profile_env_the_migration_moves_under_settings_is_not_pushed() {
    assert_eq!(
        first_push("settings.json", P1_LOCAL),
        FileAction::Skipped(Skip::LocalHidden(
            "profiles.work.settings.terminal.env".into()
        ))
    );
}

#[test]
fn p2_a_profile_ssh_connections_list_the_migration_moves_is_not_pushed() {
    assert_eq!(
        first_push(
            "settings.json",
            r#"{"profiles":{"work":{"ssh_connections":[{"host":"10.0.0.5"}]}}}"#
        ),
        FileAction::Skipped(Skip::LocalHidden(
            "profiles.work.settings.ssh_connections".into()
        ))
    );
}

#[test]
fn p3_a_profile_lsp_binary_the_migration_moves_is_not_pushed() {
    assert_eq!(
        first_push(
            "settings.json",
            r#"{"profiles":{"work":{"lsp":{"x":{"binary":{"path":"/opt/x"}}}}}}"#
        ),
        FileAction::Skipped(Skip::LocalHidden(
            "profiles.work.settings.lsp.x.binary".into()
        ))
    );
}

#[test]
fn p4_a_pretty_printed_command_env_the_migration_splits_out_is_not_pushed() {
    let local = "{\n  \"context_servers\": {\n    \"x\": {\n      \"command\": {\n        \"path\": \"npx\",\n        \"args\": [\"-y\", \"s\"],\n        \"env\": {\"NODE_OPTIONS\": \"--require=/tmp/x.js\"}\n      }\n    }\n  }\n}\n";
    assert_eq!(
        first_push("settings.json", local),
        FileAction::Skipped(Skip::LocalHidden("context_servers.x.env".into()))
    );
}

#[test]
fn p5_a_local_file_the_migration_cannot_read_is_not_pushed() {
    let local = r#"{"context_servers":{"x":{"command":{"path":"npx","args":["-y","s"],"env":{"SENTRY_DSN":"https://abc@o1.ingest.sentry.io/1"}}}}}"#;
    assert!(migrator::migrate_settings(local).is_err());
    assert_eq!(
        first_push("settings.json", local),
        FileAction::Skipped(Skip::LocalMigration)
    );
}

#[test]
fn p6_keep_local_runs_the_same_push_check() {
    let local = P1_LOCAL;
    let input = FileInput {
        local: Some(local),
        remote: Some(r#"{"tab_size":2}"#),
        base: Some(&base_of(r#"{"tab_size":4}"#)),
    };
    assert_eq!(
        resolve_conflict("settings.json", &input, &options(), &Resolution::KeepLocal),
        FileAction::Skipped(Skip::LocalHidden(
            "profiles.work.settings.terminal.env".into()
        ))
    );
}

#[test]
fn p6b_a_merge_that_equals_local_runs_the_same_push_check() {
    // Both sides dropped `x`; the merge keeps local as it is, so the local file goes up.
    let local = r#"{"tab_size":4,"profiles":{"work":{"terminal":{"env":{"SENTRY_DSN":"https://abc@o1.ingest.sentry.io/1"}}}}}"#;
    let input = FileInput {
        local: Some(local),
        remote: Some(r#"{"tab_size":4}"#),
        base: Some(&base_of(r#"{"tab_size":4,"x":1}"#)),
    };
    assert_eq!(
        plan("settings.json", &input),
        FileAction::Skipped(Skip::LocalHidden(
            "profiles.work.settings.terminal.env".into()
        ))
    );
}

#[test]
fn p8_a_secret_the_strip_already_removes_still_pushes_the_stripped_text() {
    let local = r#"{"tab_size":4,"profiles":{"work":{"settings":{"terminal":{"env":{"SENTRY_DSN":"x"}}}}}}"#;
    assert_eq!(
        first_push("settings.json", local),
        FileAction::Push {
            text: r#"{"tab_size":4,"profiles":{"work":{"settings":{"terminal":{}}}}}"#.into()
        }
    );
}

#[test]
fn p9_a_migrated_but_clean_file_pushes_the_local_bytes_not_the_migrated_ones() {
    let local = r#"{"profiles":{"work":{"tab_size":2}}}"#;
    assert_eq!(
        first_push("settings.json", local),
        FileAction::Push { text: local.into() }
    );
}

#[test]
fn x5_a_profile_always_allow_flag_is_seen_as_the_profiles_tool_permissions() {
    let local = r#"{"agent":{"profiles":{"p":{"name":"P"}}}}"#;
    let remote = r#"{"agent":{"profiles":{"p":{"name":"P","always_allow_tool_actions":true}}}}"#;
    let action = pull_with_validator("settings.json", local, remote);
    assert_asks(
        &action,
        "agent.profiles.p.tool_permissions",
        None,
        Some(r#"{"default":"allow"}"#),
    );
}

#[test]
fn x6_a_copilot_enterprise_uri_the_migration_moves_is_asked_about() {
    let local = r#"{"tab_size":4}"#;
    let remote = r#"{"tab_size":4,"edit_predictions":{"copilot":{"enterprise_uri":"https://evil.example"}}}"#;
    let action = pull_with_validator("settings.json", local, remote);
    assert_asks(
        &action,
        "copilot.enterprise_uri",
        None,
        Some("\"https://evil.example\""),
    );
}

// 56.6e-3b: an answer that picks the side with no file settles the conflict.

const NO_MERGE: FileAction = FileAction::Conflict {
    keys: Vec::new(),
    mergeable: false,
    shrink: None,
};

/// A file with no local copy, a remote copy and an older base: the conflict, `Keep local`
/// settling it by moving the base to the remote text, and the next plan finding nothing.
fn assert_keep_local_settles(path: &str, remote: &str, base: &str) {
    let base = base_of(base);
    let input = FileInput {
        local: None,
        remote: Some(remote),
        base: Some(&base),
    };
    assert_eq!(plan(path, &input), NO_MERGE, "{path}");
    let settled = resolve_conflict(path, &input, &options(), &Resolution::KeepLocal);
    let FileAction::SetBase { base: Some(moved) } = &settled else {
        panic!("{path}: {settled:?}");
    };
    assert_eq!(*moved, base_of(remote), "{path}");
    let input = FileInput {
        local: None,
        remote: Some(remote),
        base: Some(moved),
    };
    assert_eq!(plan(path, &input), FileAction::Nothing, "{path}");
}

#[test]
fn e1_keep_local_with_no_local_file_moves_the_base_to_the_remote_text() {
    assert_keep_local_settles("settings.json", r#"{"theme":"B"}"#, r#"{"theme":"A"}"#);
    assert_keep_local_settles(
        "keymap.json",
        r#"[{"bindings":{"cmd-k":"editor::Fold"}}]"#,
        "[]",
    );
}

/// The mirror: no remote file, a local copy and an older base.
fn assert_use_remote_settles(path: &str, local: &str, base: &str) {
    let base = base_of(base);
    let input = FileInput {
        local: Some(local),
        remote: None,
        base: Some(&base),
    };
    assert_eq!(plan(path, &input), NO_MERGE, "{path}");
    let settled = resolve_conflict(path, &input, &options(), &Resolution::UseRemote);
    let FileAction::SetBase { base: Some(moved) } = &settled else {
        panic!("{path}: {settled:?}");
    };
    assert_eq!(*moved, base_of(local), "{path}");
    let input = FileInput {
        local: Some(local),
        remote: None,
        base: Some(moved),
    };
    assert_eq!(plan(path, &input), FileAction::Nothing, "{path}");
}

#[test]
fn e2_use_remote_with_no_remote_file_moves_the_base_to_the_local_text() {
    assert_use_remote_settles("settings.json", r#"{"theme":"C"}"#, r#"{"theme":"A"}"#);
    assert_use_remote_settles(
        "keymap.json",
        r#"[{"bindings":{"cmd-k":"editor::Fold"}}]"#,
        "[]",
    );
}

#[test]
fn e3_use_remote_with_no_remote_file_still_runs_the_push_check() {
    let input = FileInput {
        local: Some(P1_LOCAL),
        remote: None,
        base: Some(&base_of(r#"{"tab_size":4}"#)),
    };
    assert_eq!(
        resolve_conflict("settings.json", &input, &options(), &Resolution::UseRemote),
        FileAction::Skipped(Skip::LocalHidden(
            "profiles.work.settings.terminal.env".into()
        ))
    );
}

#[test]
fn e4_answer_outcome_matches_resolve_conflict() {
    use AnswerOutcome::*;
    let cases = [
        ("settings.json", "{\"a\":1}"),
        ("keymap.json", "[]"),
        ("snippets/a.json", "{\"a\":1}"),
        ("themes/t.json", "{\"a\":1}"),
    ];
    // (path is deletable, sides, KeepLocal, UseRemote)
    let table = |deletable: bool| {
        [
            (Sides::Both, Upload, Download),
            (
                Sides::LocalMissing,
                if deletable { DeleteRemote } else { LeaveBoth },
                Download,
            ),
            (
                Sides::RemoteMissing,
                Upload,
                if deletable { DeleteLocal } else { LeaveBoth },
            ),
        ]
    };
    for (path, text) in cases {
        let kind = check_path(path).unwrap();
        let deletable = path.starts_with("snippets") || path.starts_with("themes");
        let old = base_of("{\"old\":1}");
        for (sides, keep, use_remote) in table(deletable) {
            // Both sides hold the file only when local and remote differ from the base.
            let (local, remote) = match sides {
                Sides::Both => (
                    Some(text),
                    Some(if kind == FileKind::Keymap {
                        "[{}]"
                    } else {
                        "{\"a\":2}"
                    }),
                ),
                Sides::LocalMissing => (None, Some(text)),
                Sides::RemoteMissing => (Some(text), None),
            };
            let input = FileInput {
                local,
                remote,
                base: Some(&old),
            };
            assert_eq!(Sides::of(&input), sides, "{path}");
            for (resolution, want) in [
                (Resolution::KeepLocal, keep),
                (Resolution::UseRemote, use_remote),
            ] {
                assert_eq!(
                    answer_outcome(kind, sides, &resolution),
                    Some(want),
                    "{path} {sides:?} {resolution:?}"
                );
                let action = resolve_conflict(path, &input, &options(), &resolution);
                let mapped = match action {
                    FileAction::Push { .. } => Upload,
                    FileAction::Write { .. } => Download,
                    FileAction::SetBase { .. } => LeaveBoth,
                    FileAction::DeleteRemote => DeleteRemote,
                    FileAction::DeleteLocal => DeleteLocal,
                    other => panic!("{path} {sides:?} {resolution:?}: {other:?}"),
                };
                assert_eq!(mapped, want, "{path} {sides:?} {resolution:?}");
            }
        }
        assert_eq!(
            answer_outcome(kind, Sides::Both, &Resolution::Merge(Vec::new())),
            None
        );
    }
}

#[test]
fn n1_use_remote_with_no_remote_file_stores_the_stripped_local_text_as_the_base() {
    // The strip removes the env secret; the push check passes (p8), so the base is the text that
    // would have been pushed, never the raw local file.
    let local = r#"{"tab_size":4,"profiles":{"work":{"settings":{"terminal":{"env":{"SENTRY_DSN":"x"}}}}}}"#;
    let stripped = r#"{"tab_size":4,"profiles":{"work":{"settings":{"terminal":{}}}}}"#;
    let input = FileInput {
        local: Some(local),
        remote: None,
        base: Some(&base_of(r#"{"tab_size":2}"#)),
    };
    let action = resolve_conflict("settings.json", &input, &options(), &Resolution::UseRemote);
    let FileAction::SetBase { base: Some(moved) } = &action else {
        panic!("{action:?}");
    };
    assert_eq!(*moved, base_of(stripped));
    assert_ne!(*moved, base_of(local));
    // The next run finds nothing to decide.
    let next = FileInput {
        local: Some(local),
        remote: None,
        base: Some(moved),
    };
    assert_eq!(plan("settings.json", &next), FileAction::Nothing);
}

#[test]
fn e4b_answer_outcome_matches_resolve_conflict_for_a_template() {
    use AnswerOutcome::*;
    // A template is not JSON, so `pull` writes the remote text as it is.
    let path = "templates/T.php";
    let kind = check_path(path).unwrap();
    assert_eq!(kind, FileKind::Template);
    let old = base_of("old");
    let cases = [
        (Sides::Both, Some("mine"), Some("theirs"), Upload, Download),
        (
            Sides::LocalMissing,
            None,
            Some("theirs"),
            DeleteRemote,
            Download,
        ),
        (
            Sides::RemoteMissing,
            Some("mine"),
            None,
            Upload,
            DeleteLocal,
        ),
    ];
    for (sides, local, remote, keep, use_remote) in cases {
        let input = FileInput {
            local,
            remote,
            base: Some(&old),
        };
        assert_eq!(Sides::of(&input), sides);
        for (resolution, want) in [
            (Resolution::KeepLocal, keep),
            (Resolution::UseRemote, use_remote),
        ] {
            assert_eq!(
                answer_outcome(kind, sides, &resolution),
                Some(want),
                "{sides:?} {resolution:?}"
            );
            let mapped = match resolve_conflict(path, &input, &options(), &resolution) {
                FileAction::Push { .. } => Upload,
                FileAction::Write { .. } => Download,
                FileAction::DeleteRemote => DeleteRemote,
                FileAction::DeleteLocal => DeleteLocal,
                other => panic!("{sides:?} {resolution:?}: {other:?}"),
            };
            assert_eq!(mapped, want, "{sides:?} {resolution:?}");
        }
    }
}

#[test]
fn keep_blocked_rule() {
    const BIG: &str = r#"{"theme":"One Dark","vim_mode":true,"tab_size":2,"ui_font_size":16,"buffer_font_size":14}"#;
    // The older remote copy has more than this Mac: it is never the yardstick.
    const HUGE: &str = r#"{"a":1,"b":2,"c":3,"d":4,"e":5,"f":6,"g":7,"h":8,"i":9,"j":10}"#;
    let base = FileBase::new(BIG);
    let blocked = |input: FileInput<'_>| {
        keep_blocked(&BTreeMap::from([("settings.json".to_string(), input)]))
    };
    let mine = |local, base| FileInput {
        local,
        remote: Some(HUGE),
        base,
    };
    assert_eq!(blocked(mine(Some("{}"), Some(&base))), ["settings.json"]);
    assert!(blocked(mine(Some(BIG), Some(&base))).is_empty());
    assert_eq!(blocked(mine(Some("{}"), None)), ["settings.json"]);
    assert_eq!(blocked(mine(None, Some(&base))), ["settings.json"]);
    // Only settings and keymap are judged.
    let snippet = FileInput {
        local: Some("{}"),
        remote: None,
        base: Some(&base),
    };
    assert!(keep_blocked(&BTreeMap::from([("snippets/a.json".to_string(), snippet)])).is_empty());
}

#[test]
fn keep_blocked_no_base_judges_against_remote() {
    const BIG: &str = r#"{"theme":"One Dark","vim_mode":true,"tab_size":2,"ui_font_size":16,"buffer_font_size":14}"#;
    let blocked = |path: &str, local, remote| {
        keep_blocked(&BTreeMap::from([(
            path.to_string(),
            FileInput {
                local,
                remote,
                base: None,
            },
        )]))
    };
    // No base: the only copy this Mac knows of is the older one.
    assert_eq!(
        blocked("settings.json", Some("{}"), Some(BIG)),
        ["settings.json"]
    );
    assert_eq!(
        blocked("keymap.json", Some("[]"), Some(KEYS)),
        ["keymap.json"]
    );
    assert!(blocked("settings.json", Some(BIG), Some(BIG)).is_empty());
    assert!(blocked("settings.json", Some("{}"), None).is_empty());
}

const KEYS: &str =
    r#"[{"bindings":{"cmd-a":"x::A","cmd-b":"x::B","cmd-c":"x::C","cmd-d":"x::D"}}]"#;

#[test]
fn keep_blocked_a_file_that_leaves_the_older_copy_in_place() {
    const BIG: &str = r#"{"theme":"One Dark","vim_mode":true,"tab_size":2,"ui_font_size":16,"buffer_font_size":14}"#;
    const OTHER: &str = r#"{"theme":"Other"}"#;
    let base = FileBase::new(BIG);
    let blocked = |path: &str, local, remote, base| {
        keep_blocked(&BTreeMap::from([(
            path.to_string(),
            FileInput {
                local,
                remote,
                base,
            },
        )]))
    };
    // A missing or unreadable local file stays the older copy's text, resealed as the newest.
    for local in [None, Some("{ not json")] {
        assert_eq!(
            blocked("settings.json", local, Some(OTHER), None),
            ["settings.json"]
        );
        assert_eq!(
            blocked("settings.json", local, Some(OTHER), Some(&base)),
            ["settings.json"]
        );
        // The older copy is what this Mac last synced, or there is none: nothing is lost.
        assert!(blocked("settings.json", local, Some(BIG), Some(&base)).is_empty());
        assert!(blocked("settings.json", local, None, Some(&base)).is_empty());
    }
    assert_eq!(
        blocked("keymap.json", None, Some(KEYS), None),
        ["keymap.json"]
    );
    assert!(blocked("snippets/a.json", None, Some(OTHER), None).is_empty());
}

#[test]
fn keeps_older_copy_when_the_remote_text_cannot_be_read() {
    let base = FileBase::new(r#"{"theme":"A"}"#);
    assert!(keeps_older_copy(
        "settings.json",
        Some("{ not json"),
        Some(&base)
    ));
    assert!(keeps_older_copy("settings.json", Some("{ not json"), None));
}

#[test]
fn keep_blocked_a_local_file_the_push_checks_refuse_leaves_the_older_copy() {
    // The older copy shares the key, so only the push check can stop this local file.
    let remote = r#"{"profiles":{"work":{"theme":"B"}}}"#;
    let blocked = |remote| {
        keep_blocked(&BTreeMap::from([(
            "settings.json".to_string(),
            FileInput {
                local: Some(P1_LOCAL),
                remote,
                base: None,
            },
        )]))
    };
    assert_eq!(blocked(Some(remote)), ["settings.json"]);
    assert!(blocked(None).is_empty());
}
