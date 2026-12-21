use super::*;
use crate::engine::{
    FileAction, FileInput, Generations, PlanOptions, Resolution, Skip, plan_file, resolve_conflict,
};
use crate::state::FileBase;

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

/// `path` planned with the base equal to the remote text (the hazard: the remote is what the
/// last run saw, the local file changed).
fn plan_against_base(path: &str, local: &str, remote: &str) -> FileAction {
    let base = FileBase::new(remote);
    plan_file(
        path,
        &FileInput {
            local: Some(local),
            remote: Some(remote),
            base: Some(&base),
        },
        &options(),
    )
}

fn held(names: &[&str], removed: usize, changed: usize, total: usize) -> FileAction {
    FileAction::Conflict {
        keys: Vec::new(),
        mergeable: false,
        shrink: Some(Shrink {
            names: names.iter().map(ToString::to_string).collect(),
            removed,
            changed,
            total,
            held: true,
        }),
    }
}

fn is_push(action: &FileAction, local: &str) -> bool {
    matches!(action, FileAction::Push { text } if text == local)
}

const B4: &str =
    r#"{"theme":"One Dark","vim_mode":true,"tab_size":2,"languages":{"PHP":{"tab_size":4}}}"#;
const L4: &str = r#"{"theme":"Driftwood","ui_font_size":16}"#;

#[test]
fn e1_a_small_local_file_over_a_big_remote_is_held_and_its_debug_has_no_values() {
    let action = plan_against_base("settings.json", L4, B4);
    assert_eq!(
        action,
        held(&["languages", "tab_size", "vim_mode"], 3, 1, 4)
    );
    let debug = format!("{action:?}");
    for value in ["One Dark", "Driftwood", "16", "PHP"] {
        assert!(!debug.contains(value), "{value} in {debug}");
    }
}

#[test]
fn e1b_changed_values_count_toward_the_lost_minimum() {
    let remote = r#"{"theme":"One Dark","ui_font_size":14,"buffer_font_size":15,"vim_mode":true}"#;
    let local = r#"{"theme":"Driftwood","ui_font_size":16,"buffer_font_size":17,"project_panel":{"dock":"left"}}"#;
    assert_eq!(
        plan_against_base("settings.json", local, remote),
        held(&["vim_mode"], 1, 3, 4)
    );
}

#[test]
fn e2_losing_half_the_file_is_a_shrink_even_for_one_key() {
    assert_eq!(
        plan_against_base("settings.json", "{}", r#"{"theme":"A"}"#),
        held(&["theme"], 1, 0, 1)
    );
}

#[test]
fn e3_a_blank_local_file_is_refused_before_the_guard_sees_it() {
    let action = plan_against_base("settings.json", "  \n", r#"{"a":1,"b":2}"#);
    assert!(
        matches!(action, FileAction::Skipped(Skip::Local(_))),
        "{action:?}"
    );
}

#[test]
fn e4_one_key_lost_of_three_still_pushes() {
    let local = r#"{"a":1,"b":2}"#;
    let action = plan_against_base("settings.json", local, r#"{"a":1,"b":2,"c":3}"#);
    assert!(is_push(&action, local), "{action:?}");
}

#[test]
fn e5_two_lost_keys_of_five_hold_at_three_but_not_at_two() {
    let remote = r#"{"a":1,"b":2,"c":3,"d":4,"e":5}"#;
    assert_eq!(
        plan_against_base("settings.json", r#"{"a":9,"b":9,"c":3,"d":4}"#, remote),
        held(&["e"], 1, 2, 5)
    );
    let local = r#"{"a":9,"b":2,"c":3,"d":4}"#;
    let action = plan_against_base("settings.json", local, remote);
    assert!(is_push(&action, local), "{action:?}");
}

#[test]
fn e6_changes_and_additions_without_a_removal_push() {
    let local = r#"{"a":9,"b":9,"c":9,"d":1}"#;
    let action = plan_against_base("settings.json", local, r#"{"a":1,"b":2,"c":3}"#);
    assert!(is_push(&action, local), "{action:?}");
}

#[test]
fn e7_key_names_are_made_safe_to_show() {
    let action = plan_against_base("settings.json", "{}", "{\"a\u{202e}b\":1,\"c\":2}");
    let FileAction::Conflict {
        shrink: Some(shrink),
        ..
    } = &action
    else {
        panic!("{action:?}");
    };
    assert_eq!(shrink.names, ["a?b", "c"]);
    assert!(!format!("{action:?}").contains('\u{202e}'));
}

#[test]
fn names_stop_at_twenty() {
    let remote: Vec<String> = (0..30).map(|n| format!("\"k{n:02}\":1")).collect();
    let remote = format!("{{{}}}", remote.join(","));
    let FileAction::Conflict {
        shrink: Some(shrink),
        ..
    } = plan_against_base("settings.json", "{}", &remote)
    else {
        panic!("not held");
    };
    assert_eq!((shrink.removed, shrink.total), (30, 30));
    assert_eq!(shrink.names.len(), 20);
    assert_eq!(shrink.names.first().map(String::as_str), Some("k00"));
}

const KEYS_REMOTE: &str =
    r#"[{"context":"Editor","bindings":{"cmd-k":"editor::Fold","cmd-j":"editor::Unfold"}}]"#;

#[test]
fn e8_a_template_keymap_with_no_bindings_over_a_bound_one_is_held() {
    let template = "// keymap\n[\n  {\"context\": \"Workspace\", \"bindings\": {\n    // \"shift shift\": \"file_finder::Toggle\"\n  }},\n  {\"context\": \"Editor\", \"bindings\": {}},\n]\n";
    assert_eq!(
        plan_against_base("keymap.json", template, KEYS_REMOTE),
        held(&[], 2, 0, 2)
    );
}

#[test]
fn e9_a_binding_is_the_context_and_the_keystroke() {
    let remote = r#"[{"context":"Editor","bindings":{"a":"x::A","b":"x::B","c":"x::C"}}]"#;
    let moved = r#"[{"context":"Workspace","bindings":{"a":"x::A","b":"x::B","c":"x::C"}}]"#;
    assert_eq!(
        plan_against_base("keymap.json", moved, remote),
        held(&[], 3, 0, 3)
    );
    let local = r#"[{"context":"Editor","bindings":{"a":"x::A","b":"x::B"}}]"#;
    let action = plan_against_base("keymap.json", local, remote);
    assert!(is_push(&action, local), "{action:?}");
}

#[test]
fn e15_a_keymap_that_is_not_an_array_has_no_bindings() {
    assert_eq!(
        plan_against_base("keymap.json", "{}", KEYS_REMOTE),
        held(&[], 2, 0, 2)
    );
}

#[test]
fn e10_an_automatic_merge_that_pushes_is_held_too() {
    let base = FileBase::new(r#"{"a":1,"b":1,"c":1,"d":1}"#);
    let action = plan_file(
        "settings.json",
        &FileInput {
            local: Some(r#"{"a":2}"#),
            remote: Some(r#"{"a":2,"b":1,"c":1,"d":1}"#),
            base: Some(&base),
        },
        &options(),
    );
    assert_eq!(action, held(&["b", "c", "d"], 3, 0, 4));
}

fn answer(local: &str, remote: &str, resolution: &Resolution) -> FileAction {
    let base = FileBase::new(remote);
    let input = FileInput {
        local: Some(local),
        remote: Some(remote),
        base: Some(&base),
    };
    resolve_conflict(&gens(), "settings.json", &input, &options(), resolution)
        .unwrap_or_else(|rollback| panic!("{rollback:?}"))
}

#[test]
fn e11_keep_local_on_a_held_push_uploads_anyway() {
    let action = answer(L4, B4, &Resolution::KeepLocal);
    assert!(is_push(&action, L4), "{action:?}");
}

#[test]
fn e12_use_remote_on_a_held_push_backs_up_and_takes_the_remote() {
    let action = answer(L4, B4, &Resolution::UseRemote);
    let FileAction::Write {
        text,
        base,
        backup: true,
        ..
    } = &action
    else {
        panic!("{action:?}");
    };
    assert_eq!(*base, FileBase::new(B4));
    let parse = |text: &str| serde_json::from_str::<serde_json::Value>(text).ok();
    assert_eq!(parse(text.as_str()), parse(B4));
}

#[test]
fn e13_a_real_conflict_carries_the_shrink_but_is_not_held() {
    let base = FileBase::new(r#"{"a":1,"b":1,"c":1}"#);
    let action = plan_file(
        "settings.json",
        &FileInput {
            local: Some(r#"{"a":2}"#),
            remote: Some(r#"{"a":3,"b":1,"c":1}"#),
            base: Some(&base),
        },
        &options(),
    );
    assert_eq!(
        action,
        FileAction::Conflict {
            keys: vec!["a".to_string()],
            mergeable: true,
            shrink: Some(Shrink {
                names: vec!["b".to_string(), "c".to_string()],
                removed: 2,
                changed: 1,
                total: 3,
                held: false,
            }),
        }
    );
}

#[test]
fn e14_other_kinds_are_not_guarded() {
    let local = "{}";
    let action = plan_against_base("snippets/a.json", local, r#"{"a":1,"b":2}"#);
    assert!(is_push(&action, local), "{action:?}");
}

#[test]
fn unparseable_text_has_no_entries() {
    assert!(entries(FileKind::Settings, "{").is_empty());
    assert!(entries(FileKind::Settings, "[1]").is_empty());
    assert!(entries(FileKind::Keymap, r#"{"a":1}"#).is_empty());
}

#[test]
fn f1_a_merge_answer_that_ends_in_a_push_is_held_like_an_automatic_one() {
    let base = FileBase::new(r#"{"a":1,"b":1,"c":1}"#);
    let input = FileInput {
        local: Some(r#"{"a":2}"#),
        remote: Some(r#"{"a":3,"b":1,"c":1}"#),
        base: Some(&base),
    };
    for choices in [vec![], vec![("a".to_string(), crate::Side::Local)]] {
        let action = resolve_conflict(
            &gens(),
            "settings.json",
            &input,
            &options(),
            &Resolution::Merge(choices.clone()),
        )
        .unwrap_or_else(|rollback| panic!("{rollback:?}"));
        assert_eq!(action, held(&["b", "c"], 2, 1, 3), "{choices:?}");
    }
}

#[test]
fn f3_i_losing_exactly_half_the_file_is_a_shrink() {
    assert_eq!(
        plan_against_base("settings.json", r#"{"a":1}"#, r#"{"a":1,"b":2}"#),
        held(&["b"], 1, 0, 2)
    );
}

#[test]
fn f3_ii_an_unbind_entry_counts_and_differs_from_a_binding_with_the_same_keystroke() {
    let remote = r#"[{"context":"Editor","unbind":{"c":"x::C"}}]"#;
    let local = r#"[{"context":"Editor","bindings":{}}]"#;
    assert_eq!(
        plan_against_base("keymap.json", local, remote),
        held(&[], 1, 0, 1)
    );
    let bound = r#"[{"context":"Editor","bindings":{"a":"x::A","b":"x::B"}}]"#;
    let unbound = r#"[{"context":"Editor","unbind":{"a":"x::A","b":"x::B"}}]"#;
    assert_eq!(
        plan_against_base("keymap.json", unbound, bound),
        held(&[], 2, 0, 2)
    );
}

#[test]
fn f3_iii_the_same_keystroke_with_another_action_counts_as_changed() {
    let remote = r#"[{"context":"Editor","bindings":{"a":"x::A","b":"x::B","c":"x::C"}}]"#;
    let local = r#"[{"context":"Editor","bindings":{"a":"x::Z","b":"x::Y"}}]"#;
    assert_eq!(
        plan_against_base("keymap.json", local, remote),
        held(&[], 1, 2, 3)
    );
}

/// The stock template as a JSON object, to build files from.
fn template_object() -> serde_json::Map<String, serde_json::Value> {
    match crate::jsonc::parse(TEMPLATE).map(|parsed| to_json(&parsed.root)) {
        Ok(serde_json::Value::Object(object)) => object,
        other => panic!("{other:?}"),
    }
}

fn text_of(object: &serde_json::Map<String, serde_json::Value>) -> String {
    serde_json::Value::Object(object.clone()).to_string()
}

#[test]
fn the_template_key_list_is_the_assets_top_level_keys() {
    let keys: Vec<&str> = template_keys().iter().map(String::as_str).collect();
    let object = template_object();
    let mut want: Vec<&str> = object.keys().map(String::as_str).collect();
    want.sort_unstable();
    assert_eq!(keys, want);
    assert!(
        keys.contains(&"theme") && keys.contains(&"project_panel"),
        "{keys:?}"
    );
}

#[test]
fn f2_a_recreated_template_over_a_remote_with_one_extra_key_is_held() {
    let mut remote = template_object();
    remote.insert("vim_mode".into(), true.into());
    remote.insert("theme".into(), "One Dark".into());
    let action = plan_against_base("settings.json", TEMPLATE, &text_of(&remote));
    let FileAction::Conflict {
        shrink: Some(shrink),
        ..
    } = &action
    else {
        panic!("not held: {action:?}");
    };
    assert_eq!(shrink.names, ["vim_mode"]);
    assert_eq!((shrink.removed, shrink.changed, shrink.total), (1, 1, 11));
    assert!(shrink.held);
}

#[test]
fn f2_b_a_small_file_with_a_key_of_its_own_is_not_held_by_the_template_rule() {
    let mut remote = template_object();
    remote.insert("vim_mode".into(), true.into());
    let local = text_of(&remote);
    remote.insert("tab_size".into(), 2.into());
    let action = plan_against_base("settings.json", &local, &text_of(&remote));
    assert!(is_push(&action, &local), "{action:?}");
}

#[test]
fn f2_c_a_custom_key_next_to_the_template_keys_is_not_held() {
    let mut remote = template_object();
    let mut local = remote.clone();
    local.insert("my_own_key".into(), 1.into());
    remote.insert("tab_size".into(), 2.into());
    let local = text_of(&local);
    let action = plan_against_base("settings.json", &local, &text_of(&remote));
    assert!(is_push(&action, &local), "{action:?}");
}

/// The stock settings file names the command as the palette shows it ("zenith:", not "zed:").
#[test]
fn the_template_names_the_zenith_command() {
    assert!(TEMPLATE.contains("`zenith: open default settings`"));
    assert!(!TEMPLATE.contains("`zed:"), "{TEMPLATE}");
}
