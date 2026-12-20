use super::*;

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| (*id).to_string()).collect()
}

fn set(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|id| (*id).to_string()).collect()
}

fn here(installed: &[&str]) -> LocalExtensions {
    LocalExtensions {
        installed: set(installed),
        ..LocalExtensions::default()
    }
}

fn many(count: usize) -> Vec<String> {
    (0..count).map(|n| format!("e{n:03}")).collect()
}

#[test]
fn joining_lists_what_is_installed_and_offers_the_rest() {
    let plan = plan_extensions(
        Some(&here(&["php"])),
        &ids(&["blade", "php", "toml"]),
        &[],
        &[],
    );
    assert_eq!(plan.remote, ids(&["blade", "php", "toml"]));
    assert!(!plan.changed);
    assert_eq!(plan.base, ids(&["php"]));
    assert_eq!(plan.offers, ids(&["blade", "toml"]));
    assert_eq!(plan.skip, None);
}

#[test]
fn an_id_installed_here_is_added_to_the_list() {
    let plan = plan_extensions(
        Some(&here(&["php", "x"])),
        &ids(&["php"]),
        &ids(&["php"]),
        &[],
    );
    assert_eq!(plan.remote, ids(&["php", "x"]));
    assert!(plan.changed);
    assert_eq!(plan.base, ids(&["php", "x"]));
    assert_eq!(plan.offers, Vec::<String>::new());
}

#[test]
fn an_uninstall_seen_here_removes_the_id_from_the_list_and_the_base() {
    let mut local = here(&["blade"]);
    local.uninstalled = set(&["php"]);
    let plan = plan_extensions(
        Some(&local),
        &ids(&["blade", "php"]),
        &ids(&["blade", "php"]),
        &[],
    );
    assert_eq!(plan.remote, ids(&["blade"]));
    assert!(plan.changed);
    assert_eq!(plan.base, ids(&["blade"]));
    assert_eq!(plan.offers, Vec::<String>::new());
}

#[test]
fn an_uninstall_on_another_mac_is_never_put_back() {
    let local = here(&["php"]);
    let first = plan_extensions(Some(&local), &[], &ids(&["php"]), &[]);
    assert_eq!(first.remote, Vec::<String>::new());
    assert!(!first.changed);
    assert_eq!(first.base, ids(&["php"]));
    assert_eq!(first.offers, Vec::<String>::new());
    // Run again with the saved base: the same answer, still not re-added.
    let again = plan_extensions(Some(&local), &first.remote, &first.base, &first.ignored);
    assert_eq!(again, first);
}

#[test]
fn an_empty_index_changes_nothing() {
    let plan = plan_extensions(
        Some(&here(&[])),
        &ids(&["blade", "php"]),
        &ids(&["blade", "php"]),
        &[],
    );
    assert_eq!(plan.remote, ids(&["blade", "php"]));
    assert!(!plan.changed);
    assert_eq!(plan.base, ids(&["blade", "php"]));
    assert_eq!(plan.offers, Vec::<String>::new());
}

#[test]
fn an_uninstall_of_an_id_that_was_never_on_the_list_changes_nothing() {
    let mut local = here(&[]);
    local.uninstalled = set(&["php"]);
    let plan = plan_extensions(Some(&local), &ids(&["php"]), &[], &[]);
    assert_eq!(plan.remote, ids(&["php"]));
    assert!(!plan.changed);
    assert_eq!(plan.offers, Vec::<String>::new());
}

#[test]
fn dev_and_busy_ids_are_never_offered_and_never_removed() {
    let mut local = here(&[]);
    local.other = set(&["php"]);
    let plan = plan_extensions(Some(&local), &ids(&["php"]), &[], &[]);
    assert_eq!(plan.offers, Vec::<String>::new());
    let plan = plan_extensions(Some(&local), &ids(&["php"]), &ids(&["php"]), &[]);
    assert_eq!(plan.remote, ids(&["php"]));
    assert!(!plan.changed);
    assert_eq!(plan.base, ids(&["php"]));
}

#[test]
fn ignored_ids_are_not_offered_and_an_answer_adds_to_them() {
    let plan = plan_extensions(Some(&here(&[])), &ids(&["evil"]), &[], &ids(&["evil"]));
    assert_eq!(plan.offers, Vec::<String>::new());
    assert_eq!(plan.ignored, ids(&["evil"]));

    let mut local = here(&[]);
    local.ignore = ids(&["evil"]);
    let plan = plan_extensions(Some(&local), &ids(&["evil"]), &[], &[]);
    assert_eq!(plan.offers, Vec::<String>::new());
    assert_eq!(plan.ignored, ids(&["evil"]));
}

#[test]
fn a_session_snooze_hides_an_offer() {
    let mut local = here(&[]);
    local.snoozed = set(&["toml"]);
    let plan = plan_extensions(Some(&local), &ids(&["blade", "toml"]), &[], &[]);
    assert_eq!(plan.offers, ids(&["blade"]));
}

#[test]
fn without_a_store_the_list_the_base_and_the_ignores_come_back_unchanged() {
    let plan = plan_extensions(None, &ids(&["a"]), &ids(&["b"]), &ids(&["c"]));
    assert_eq!(plan.remote, ids(&["a"]));
    assert!(!plan.changed);
    assert_eq!(plan.base, ids(&["b"]));
    assert_eq!(plan.ignored, ids(&["c"]));
    assert_eq!(plan.offers, Vec::<String>::new());
    assert_eq!(plan.skip, None);
}

#[test]
fn more_than_200_installed_changes_nothing() {
    let mut local = LocalExtensions {
        installed: many(201).into_iter().collect(),
        ..LocalExtensions::default()
    };
    local.ignore = ids(&["z"]);
    let plan = plan_extensions(Some(&local), &ids(&["a"]), &ids(&["b"]), &ids(&["c"]));
    assert_eq!(plan.skip, Some(ExtSkip::TooManyHere));
    assert_eq!(plan.remote, ids(&["a"]));
    assert!(!plan.changed);
    assert_eq!(plan.base, ids(&["b"]));
    assert_eq!(plan.ignored, ids(&["c"]));
    assert_eq!(plan.offers, Vec::<String>::new());
}

#[test]
fn exactly_200_installed_is_fine() {
    let local = LocalExtensions {
        installed: many(200).into_iter().collect(),
        ..LocalExtensions::default()
    };
    let plan = plan_extensions(Some(&local), &[], &[], &[]);
    assert_eq!(plan.skip, None);
    assert_eq!(plan.remote, many(200));
}

#[test]
fn a_full_list_that_would_grow_changes_nothing() {
    let remote = many(200);
    let mut local = here(&["php"]);
    local.ignore = ids(&["z"]);
    let plan = plan_extensions(Some(&local), &remote, &ids(&["b"]), &ids(&["c"]));
    assert_eq!(plan.skip, Some(ExtSkip::ListFull));
    assert_eq!(plan.remote, remote);
    assert!(!plan.changed);
    assert_eq!(plan.base, ids(&["b"]));
    assert_eq!(plan.ignored, ids(&["c"]));
    assert_eq!(plan.offers, Vec::<String>::new());
}

#[test]
fn a_changed_list_is_sorted() {
    let plan = plan_extensions(Some(&here(&["b", "a"])), &[], &[], &[]);
    assert_eq!(plan.remote, ids(&["a", "b"]));
    assert!(plan.changed);
}

#[test]
fn an_unchanged_list_keeps_the_order_it_had() {
    let plan = plan_extensions(Some(&here(&["a", "b"])), &ids(&["b", "a"]), &[], &[]);
    assert_eq!(plan.remote, ids(&["b", "a"]));
    assert!(!plan.changed);
}

#[test]
fn the_base_forgets_ids_that_are_neither_installed_nor_listed() {
    let stale: Vec<String> = many(150);
    let plan = plan_extensions(Some(&here(&["php"])), &ids(&["php"]), &stale, &[]);
    assert_eq!(plan.base, ids(&["php"]));
}

#[test]
fn the_ignore_list_keeps_the_newest_200() {
    let ignored = many(200);
    let mut local = here(&[]);
    local.ignore = ids(&["z"]);
    let plan = plan_extensions(Some(&local), &[], &[], &ignored);
    assert_eq!(plan.ignored.len(), 200);
    assert_eq!(plan.ignored.first(), Some(&"e001".to_string()));
    assert_eq!(plan.ignored.last(), Some(&"z".to_string()));
}

#[test]
fn an_id_that_is_not_a_valid_shape_is_never_listed_or_ignored() {
    let mut local = here(&["php", "PHP", "../evil", ""]);
    local.ignore = ids(&["Bad", "ok"]);
    let plan = plan_extensions(Some(&local), &[], &[], &[]);
    assert_eq!(plan.remote, ids(&["php"]));
    assert_eq!(plan.base, ids(&["php"]));
    assert_eq!(plan.ignored, ids(&["ok"]));
}

#[test]
fn ignoring_an_id_twice_keeps_it_once() {
    let mut local = here(&[]);
    local.ignore = ids(&["toml", "evil"]);
    let plan = plan_extensions(Some(&local), &[], &[], &ids(&["toml"]));
    assert_eq!(plan.ignored, ids(&["toml", "evil"]));
}

#[test]
fn an_id_in_both_installed_and_other_is_never_listed_or_kept() {
    let mut local = here(&["php", "my-dev"]);
    local.other = set(&["my-dev"]);
    let plan = plan_extensions(Some(&local), &[], &[], &[]);
    assert_eq!(plan.remote, ids(&["php"]));
    assert_eq!(plan.base, ids(&["php"]));
    assert_eq!(plan.offers, Vec::<String>::new());
}

#[test]
fn an_id_uninstalled_and_installed_again_stays_on_the_list() {
    let mut local = here(&["php"]);
    local.uninstalled = set(&["php"]);
    let plan = plan_extensions(Some(&local), &ids(&["php"]), &ids(&["php"]), &[]);
    assert_eq!(plan.remote, ids(&["php"]));
    assert!(!plan.changed);
    assert_eq!(plan.base, ids(&["php"]));
}

#[test]
fn a_full_plan_names_the_ids_it_removed() {
    let mut local = here(&[]);
    local.uninstalled = set(&["x", "z"]);
    let plan = plan_extensions(Some(&local), &ids(&["x"]), &ids(&["x"]), &[]);
    assert!(plan.applied);
    assert_eq!(plan.removed, ids(&["x"]));
    assert_eq!(plan.remote, Vec::<String>::new());
}

#[test]
fn a_skip_or_no_store_is_not_applied() {
    let names = many(201);
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut local = here(&refs);
    local.uninstalled = set(&["x"]);
    let skipped = plan_extensions(Some(&local), &ids(&["x"]), &ids(&["x"]), &[]);
    assert_eq!(skipped.skip, Some(ExtSkip::TooManyHere));
    assert!(!skipped.applied);
    assert_eq!(skipped.removed, Vec::<String>::new());

    let none = plan_extensions(None, &ids(&["x"]), &ids(&["x"]), &[]);
    assert!(!none.applied);
    assert_eq!(none.removed, Vec::<String>::new());
}
