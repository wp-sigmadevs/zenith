use super::*;

fn local_wins(_: &str) -> Side {
    Side::Local
}

fn remote_wins(_: &str) -> Side {
    Side::Remote
}

fn merge(base: &str, local: &str, remote: &str) -> Merged {
    merge_json(base, local, remote, false, &local_wins).unwrap()
}

fn value(text: &str) -> serde_json::Value {
    to_json(&jsonc::parse(text).unwrap().root)
}

#[test]
fn changes_on_different_keys_both_apply_and_the_local_comment_stays() {
    let local = "{\n  // my note\n  \"a\": 2,\n  \"b\": 1\n}";
    let merged = merge("{\"a\":1,\"b\":1}", local, "{\"a\":1,\"b\":3}");
    assert!(merged.conflicts.is_empty());
    assert_eq!(value(&merged.text), value("{\"a\":2,\"b\":3}"));
    assert!(merged.text.contains("// my note"), "{}", merged.text);
}

#[test]
fn the_same_key_changed_both_ways_is_a_conflict_and_local_is_kept() {
    let merged = merge("{\"a\":1}", "{\"a\":2}", "{\"a\":3}");
    assert_eq!(merged.conflicts, ["a"]);
    assert_eq!(value(&merged.text), value("{\"a\":2}"));
    let picked = merge_json("{\"a\":1}", "{\"a\":2}", "{\"a\":3}", false, &remote_wins).unwrap();
    assert_eq!(picked.conflicts, ["a"]);
    assert_eq!(value(&picked.text), value("{\"a\":3}"));
}

#[test]
fn the_same_change_on_both_sides_is_no_conflict() {
    let merged = merge("{\"a\":1}", "{\"a\":2}", "{\"a\":2}");
    assert!(merged.conflicts.is_empty());
    assert_eq!(merged.text, "{\"a\":2}");
}

#[test]
fn keys_are_added_and_removed_by_the_side_that_changed_them() {
    let merged = merge(
        "{\"a\":1,\"b\":1,\"c\":1}",
        "{\"a\":1,\"b\":1,\"c\":1,\"mine\":true}",
        "{\"a\":1,\"c\":1,\"new\":[1,2]}",
    );
    assert!(merged.conflicts.is_empty());
    assert_eq!(
        value(&merged.text),
        value("{\"a\":1,\"c\":1,\"mine\":true,\"new\":[1,2]}")
    );
    // The removed key was the last one, with and without a trailing comma.
    for local in ["{\"a\":1,\"b\":1}", "{\"a\":1,\"b\":1,}"] {
        let merged = merge("{\"a\":1,\"b\":1}", local, "{\"a\":1,\"z\":9}");
        assert_eq!(value(&merged.text), value("{\"a\":1,\"z\":9}"), "{local}");
    }
}

#[test]
fn nested_objects_merge_key_by_key() {
    let base = "{\"t\":{\"x\":1,\"y\":1}}";
    let merged = merge(
        base,
        "{\"t\":{\"x\":2,\"y\":1}}",
        "{\"t\":{\"x\":1,\"y\":5}}",
    );
    assert!(merged.conflicts.is_empty());
    assert_eq!(value(&merged.text), value("{\"t\":{\"x\":2,\"y\":5}}"));
    let merged = merge(
        base,
        "{\"t\":{\"x\":2,\"y\":1}}",
        "{\"t\":{\"x\":3,\"y\":1}}",
    );
    assert_eq!(merged.conflicts, ["t.x"]);
}

#[test]
fn a_remote_object_fills_an_empty_local_file_and_empty_local_object() {
    let merged = merge("{}", "{ // keep\n}", "{\"theme\":\"X\",\"n\":{\"k\":1}}");
    assert_eq!(
        value(&merged.text),
        value("{\"theme\":\"X\",\"n\":{\"k\":1}}")
    );
    assert!(merged.text.contains("// keep"));
    let merged = merge("{}", "{\"t\":{}}", "{\"t\":{\"k\":1}}");
    assert_eq!(value(&merged.text), value("{\"t\":{\"k\":1}}"));
}

#[test]
fn hidden_local_keys_survive_and_are_not_compared() {
    let local =
        "{\"context_servers\":{\"db\":{\"env\":{\"PGPASSWORD\":\"hunter2\"},\"command\":\"x\"}}}";
    let remote = "{\"theme\":\"X\",\"context_servers\":{\"db\":{\"command\":\"x\"}}}";
    let base = "{\"context_servers\":{\"db\":{\"command\":\"x\"}}}";
    let merged = merge_json(base, local, remote, true, &remote_wins).unwrap();
    assert!(merged.conflicts.is_empty() && merged.lost_hidden.is_empty());
    assert_eq!(
        value(&merged.text),
        value(
            "{\"context_servers\":{\"db\":{\"env\":{\"PGPASSWORD\":\"hunter2\"},\"command\":\"x\"}},\"theme\":\"X\"}"
        )
    );
}

#[test]
fn removing_a_parent_reports_the_hidden_paths_below_it() {
    let base = "{\"a\":1,\"terminal\":{\"font_size\":12}}";
    let local = "{\"a\":1,\"terminal\":{\"font_size\":12,\"env\":{\"K\":\"v\"},\"working_directory\":\"/x\"}}";
    for remote in [
        "{\"a\":1}",
        "{}",
        "{\"a\":1,\"terminal\":null}",
        "{\"a\":1,\"terminal\":5}",
    ] {
        let merged = merge_json(base, local, remote, true, &remote_wins).unwrap();
        assert_eq!(
            merged.lost_hidden,
            ["terminal.env", "terminal.working_directory"],
            "{remote}"
        );
        assert!(!merged.text.contains("\"v\""), "{remote}: {}", merged.text);
    }
    // Keeping local loses nothing; a visible-only change under the parent loses nothing.
    let kept = merge_json(base, local, "{\"a\":1}", true, &local_wins).unwrap();
    assert!(kept.lost_hidden.is_empty());
    let nested = merge_json(
        base,
        local,
        "{\"a\":1,\"terminal\":{\"font_size\":9}}",
        true,
        &remote_wins,
    )
    .unwrap();
    assert!(nested.lost_hidden.is_empty() && nested.text.contains("\"v\""));
}

#[test]
fn hide_skips_keys_the_strip_rules_drop_and_refuses_an_unstripped_remote() {
    // A saved base that still has `terminal.env`: the remote has none, which is not a removal.
    let base = "{\"terminal\":{\"env\":{\"A\":\"1\"},\"x\":1}}";
    let local = "{\"terminal\":{\"env\":{\"A\":\"2\"},\"x\":1}}";
    let remote = "{\"terminal\":{\"x\":2}}";
    let hidden = merge_json(base, local, remote, true, &remote_wins).unwrap();
    assert!(hidden.conflicts.is_empty());
    assert_eq!(
        value(&hidden.text),
        value("{\"terminal\":{\"env\":{\"A\":\"2\"},\"x\":2}}")
    );
    let shown = merge_json(base, local, remote, false, &local_wins).unwrap();
    assert_eq!(shown.conflicts, ["terminal.env"]);
    // A remote that still carries a machine-local key is refused whole.
    let hostile = "{\"a\":1,\"node\":{\"path\":\"/tmp/evil\"}}";
    let err = merge_json("{}", "{\"a\":1}", hostile, true, &remote_wins);
    assert_eq!(err, Err(MergeError::Unmergeable));
}

#[test]
fn keymap_arrays_merge_per_index() {
    let base = "[{\"a\":1},{\"b\":1}]";
    let local = "[\n // mine\n {\"a\":2},\n {\"b\":1}\n]";
    let merged = merge(base, local, "[{\"a\":1},{\"b\":9}]");
    assert!(merged.conflicts.is_empty());
    assert_eq!(value(&merged.text), value("[{\"a\":2},{\"b\":9}]"));
    assert!(merged.text.contains("// mine"));
    let merged = merge(base, "[{\"a\":2},{\"b\":1}]", "[{\"a\":3},{\"b\":1}]");
    assert_eq!(merged.conflicts, ["[0]"]);
    // Different lengths on both sides: one whole-value conflict.
    let merged = merge(base, "[{\"a\":2}]", "[{\"a\":1},{\"b\":1},{\"c\":1}]");
    assert_eq!(merged.conflicts, ["[]"]);
    assert_eq!(value(&merged.text), value("[{\"a\":2}]"));
    let merged = merge(base, base, "[{\"a\":1}]");
    assert_eq!(value(&merged.text), value("[{\"a\":1}]"));
}

#[test]
fn hostile_input_is_an_error_not_a_panic() {
    for (b, l, r) in [
        ("{", "{}", "{}"),
        ("{}", "{\"a\":", "{}"),
        ("{}", "{}", "{\"a\":1,\"a\":2}"),
        ("{}", "{\"a\":1,\"a\":2}", "{}"),
    ] {
        assert!(
            merge_json(b, l, r, false, &local_wins).is_err(),
            "{b} {l} {r}"
        );
    }
    // Inserting into an object whose every member is also removed cannot be placed.
    let err = merge_json(
        "{\"t\":{\"x\":1,\"q\":1}}",
        "{\"t\":{\"x\":1}}",
        "{\"t\":{\"y\":1,\"q\":1}}",
        false,
        &local_wins,
    );
    assert!(matches!(err, Err(MergeError::Unmergeable)), "{err:?}");
}

#[test]
fn error_text_never_quotes_the_input() {
    let err = merge_json("{}", "{\"secret-text\":", "{}", false, &local_wins).unwrap_err();
    for text in [err.to_string(), format!("{err:?}")] {
        assert!(!text.contains("secret-text"), "{text}");
    }
}

#[test]
fn debug_output_never_shows_the_merged_text() {
    let local = "{\"a\":1,\"k\":\"hunter2\"}";
    let merged = merge_json("{\"a\":1}", local, "{\"a\":2}", false, &remote_wins).unwrap();
    assert!(merged.text.contains("hunter2"));
    for shown in [format!("{merged:?}"), format!("{merged:#?}")] {
        assert!(!shown.contains("hunter2"), "{shown}");
    }
}
