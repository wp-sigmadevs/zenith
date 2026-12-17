use gpui::TestAppContext;

use super::*;
use crate::{
    classify::exec_changes,
    test_support::{K, S, T, U, World, bases, remote, start},
};

const FILE: &str = "settings.json";

/// `n` changes, one `context_servers.s<i>.command` each, all in `settings.json`.
fn changes(n: usize) -> Vec<(String, ExecChange)> {
    let servers = (0..n)
        .map(|ix| format!(r#""s{ix}":{{"command":"c{ix}"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    exec_changes("{}", &format!(r#"{{"context_servers":{{{servers}}}}}"#))
        .unwrap()
        .into_iter()
        .map(|change| (FILE.to_string(), change))
        .collect()
}

/// A `terminal.shell` whose JSON is 302 characters: cut for display.
fn cut() -> (String, ExecChange) {
    let remote = format!(r#"{{"terminal":{{"shell":"{}"}}}}"#, "x".repeat(300));
    one(&remote)
}

fn one(remote: &str) -> (String, ExecChange) {
    let mut found = exec_changes("{}", remote).unwrap();
    assert_eq!(found.len(), 1);
    (FILE.to_string(), found.remove(0))
}

fn model(pending: Vec<(String, ExecChange)>) -> ExecModel {
    ExecModel::new(pending).unwrap()
}

#[test]
fn visible_escapes_the_bidi_override() {
    assert_eq!(visible("a\u{202E}b"), r"a\u{202E}b");
}

#[test]
fn visible_escapes_zero_width_and_control_characters() {
    assert_eq!(visible("a\u{200B}b"), r"a\u{200B}b");
    assert_eq!(visible("a\0b"), r"a\u{0000}b");
    assert_eq!(visible("a\nb\tc"), r"a\u{000A}b\u{0009}c");
    assert_eq!(visible("\u{1F}\u{7F}\u{85}"), r"\u{001F}\u{007F}\u{0085}");
}

#[test]
fn visible_escapes_letters_and_emoji_outside_ascii() {
    assert_eq!(visible("caf\u{E9}"), r"caf\u{00E9}");
    assert_eq!(visible("\u{1F600}"), r"\u{1F600}");
}

#[test]
fn visible_keeps_printable_ascii_as_it_is() {
    let all: String = (0x20u8..=0x7E).map(char::from).collect();
    assert_eq!(all.len(), 95);
    assert_eq!(visible(&all), all);
    assert_eq!(visible(""), "");
}

#[test]
fn split_rows_cuts_at_64_bytes() {
    assert_eq!(split_rows(""), Vec::<String>::new());
    assert_eq!(split_rows(&"a".repeat(64)), ["a".repeat(64)]);
    assert_eq!(
        split_rows(&"a".repeat(65)),
        ["a".repeat(64), "a".to_string()]
    );
}

#[test]
fn split_rows_never_splits_an_escape() {
    // `\u{202E}` is 8 bytes: 56 + 8 fits one row, 57 + 8 does not.
    assert_eq!(
        split_rows(&format!("{}\u{202E}", "a".repeat(56))),
        [format!("{}\\u{{202E}}", "a".repeat(56))]
    );
    assert_eq!(
        split_rows(&format!("{}\u{202E}", "a".repeat(57))),
        ["a".repeat(57), r"\u{202E}".to_string()]
    );
    // `\u{1F600}` is 9 bytes: 55 + 9 fits, 56 + 9 does not.
    assert_eq!(
        split_rows(&format!("{}\u{1F600}", "a".repeat(55))),
        [format!("{}\\u{{1F600}}", "a".repeat(55))]
    );
    assert_eq!(
        split_rows(&format!("{}\u{1F600}", "a".repeat(56))),
        ["a".repeat(56), r"\u{1F600}".to_string()]
    );
}

#[test]
fn split_rows_put_together_are_the_visible_text() {
    let text: String = ["a", "\u{E9}", "\u{1F600}", "\n", "\u{200B}", "bc"]
        .iter()
        .cycle()
        .take(20_000)
        .copied()
        .collect();
    let rows = split_rows(&text);
    assert_eq!(rows.concat(), visible(&text));
    for row in &rows {
        assert!(row.len() <= ROW_CHARS);
        assert!(row.is_ascii());
        // No escape is cut: every `\u{` in a row is closed in it.
        assert_eq!(row.matches(r"\u{").count(), row.matches('}').count());
        assert!(!row.ends_with('\\') && !row.ends_with(r"\u"));
    }
    assert!(rows.len() > 100);
}

#[test]
fn rows_show_escaped_text() {
    let (_, change) = one("{\"proxy\":\"a\u{202E}b\"}");
    let model = model(vec![("x\u{202E}.json".to_string(), change)]);
    assert_eq!(
        model.rows(),
        [Row {
            file: r"x\u{202E}.json".to_string(),
            path: "proxy".to_string(),
            local: None,
            remote: Some(r#""a\u{202E}b""#.to_string()),
            cut: false,
            opened: false,
        }]
    );
}

#[test]
fn the_local_value_is_escaped_too() {
    let found = exec_changes("{\"proxy\":\"a\u{202E}b\"}", r#"{"proxy":"c"}"#).unwrap();
    let model = model(vec![(FILE.to_string(), found[0].clone())]);
    let row = &model.rows()[0];
    assert_eq!(row.local.as_deref(), Some(r#""a\u{202E}b""#));
    assert_eq!(row.remote.as_deref(), Some(r#""c""#));
}

#[test]
fn typed_escape_text_shows_apart_from_a_real_escape() {
    // JSON writes the backslash of typed text twice; ours is a single one.
    let (_, typed) = one(r#"{"proxy":"\\u{202E}"}"#);
    let (_, real) = one("{\"proxy\":\"\u{202E}\"}");
    let (typed, real) = (
        model(vec![(FILE.into(), typed)]),
        model(vec![(FILE.into(), real)]),
    );
    assert_eq!(typed.rows()[0].remote.as_deref(), Some(r#""\\u{202E}""#));
    assert_eq!(real.rows()[0].remote.as_deref(), Some(r#""\u{202E}""#));
}

#[test]
fn a_cut_value_is_marked_and_shows_its_cut_escaped() {
    let model = model(vec![cut()]);
    let rows = model.rows();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].cut);
    assert!(!rows[0].opened);
    assert_eq!(
        rows[0].remote.as_deref(),
        Some(
            format!(
                "\"{x} \\u{{2026}}[102 chars hidden]\\u{{2026}} {x}\"",
                x = "x".repeat(99)
            )
            .as_str()
        )
    );
}

#[test]
fn a_whole_value_is_not_cut_and_applies_at_once() {
    let model = model(changes(1));
    assert!(!model.rows()[0].cut);
    assert!(model.can_apply());
    assert_eq!(model.approve().map(<[_]>::len), Some(1));
}

#[test]
fn a_cut_value_blocks_apply_until_it_is_opened() {
    let mut model = model(vec![cut()]);
    assert_eq!(model.unopened(), 1);
    assert!(!model.can_apply());
    assert!(model.approve().is_none());

    let rows = model.open_row(0).unwrap();
    let lengths: Vec<usize> = rows.iter().map(String::len).collect();
    assert_eq!(lengths, [64, 64, 64, 64, 46]);
    assert!(rows[0].starts_with("\"xxx"));
    assert!(model.rows()[0].opened);
    assert_eq!(model.unopened(), 0);
    assert!(model.can_apply());
    assert_eq!(model.approve().map(<[_]>::len), Some(1));
}

#[test]
fn opening_a_row_that_is_not_on_the_page_changes_nothing() {
    // 25 changes; the 21st (first of page 2) is cut.
    let mut pending = changes(25);
    pending[20] = cut();
    let mut model = model(pending);
    assert_eq!(model.pages(), 2);

    assert!(model.open_row(20).is_none());
    assert!(model.open_row(21).is_none());
    assert!(model.open_row(usize::MAX).is_none());
    assert_eq!(model.unopened(), 1);

    assert!(model.next_page());
    assert!(model.open_row(0).is_some());
    assert_eq!(model.unopened(), 0);
}

#[test]
fn a_removed_value_has_nothing_to_open() {
    let found = exec_changes(r#"{"proxy":"http://a"}"#, "{}").unwrap();
    let mut model = model(vec![(FILE.to_string(), found[0].clone())]);
    let row = &model.rows()[0];
    assert_eq!(row.local.as_deref(), Some(r#""http://a""#));
    assert_eq!(row.remote, None);
    assert!(!row.cut);
    assert!(model.open_row(0).is_none());
    assert!(model.can_apply());
}

#[test]
fn pages_hold_twenty_rows() {
    assert!(ExecModel::new(Vec::new()).is_none());
    for (count, pages) in [(1, 1), (20, 1), (21, 2), (40, 2), (41, 3)] {
        assert_eq!(model(changes(count)).pages(), pages, "{count} changes");
    }
    let mut model = model(changes(45));
    assert_eq!(model.page(), 0);
    assert_eq!(model.rows().len(), 20);
    assert_eq!(model.rows()[0].path, "context_servers.s0.command");
    assert!(model.next_page());
    assert_eq!(model.rows()[0].path, "context_servers.s20.command");
    assert!(model.next_page());
    assert_eq!(model.page(), 2);
    assert_eq!(model.rows().len(), 5);
    assert_eq!(model.rows()[4].path, "context_servers.s44.command");
}

#[test]
fn every_page_must_have_been_shown_before_apply() {
    let mut model = model(changes(45));
    assert_eq!(model.unseen_pages(), 2);
    assert!(!model.can_apply());
    assert!(model.approve().is_none());

    assert!(model.next_page());
    assert_eq!(model.unseen_pages(), 1);
    // Going back does not undo a page seen, and does not make the second one seen.
    assert!(model.prev_page());
    assert_eq!(model.page(), 0);
    assert_eq!(model.unseen_pages(), 1);
    assert!(!model.can_apply());

    assert!(model.next_page());
    assert!(model.next_page());
    assert_eq!(model.unseen_pages(), 0);
    assert!(model.can_apply());
    assert!(!model.next_page());
    assert_eq!(model.page(), 2);
    assert!(model.prev_page());
    assert!(model.can_apply());
}

#[test]
fn the_first_page_cannot_go_back() {
    let mut model = model(changes(3));
    assert!(!model.prev_page());
    assert!(!model.next_page());
    assert_eq!(model.page(), 0);
}

#[test]
fn a_cut_row_on_a_later_page_blocks_apply() {
    let mut pending = changes(22);
    pending[21] = cut();
    let mut model = model(pending);
    assert!(model.next_page());
    assert_eq!(model.unseen_pages(), 0);
    assert!(!model.can_apply());
    assert!(model.open_row(1).is_some());
    assert!(model.can_apply());
}

#[test]
fn approve_gives_exactly_the_pending_changes_in_order() {
    let pending = changes(3);
    let model = model(pending.clone());
    assert_eq!(model.approve(), Some(pending.as_slice()));
    assert_eq!(model.len(), 3);
}

#[test]
fn a_repeated_change_is_kept_once() {
    let mut pending = changes(2);
    pending.insert(1, pending[0].clone());
    assert_eq!(pending.len(), 3);
    let model = model(pending);
    assert_eq!(model.len(), 2);
    assert_eq!(model.rows()[1].path, "context_servers.s1.command");
}

#[test]
fn files_are_listed_once_in_order() {
    let mut pending = changes(3);
    pending[1].0 = "keymap.json".to_string();
    assert_eq!(model(pending).files(), ["settings.json", "keymap.json"]);
}

#[test]
fn many_equal_changes_are_deduplicated_in_linear_time() {
    // 20 000 array elements: one shown path, one remote value, only the index differs.
    let items = vec![r#"{"bin":1}"#; 20_000].join(",");
    let pending: Vec<_> = exec_changes("{}", &format!(r#"{{"x":[{items}]}}"#))
        .unwrap()
        .into_iter()
        .map(|change| (FILE.to_string(), change))
        .collect();
    assert_eq!(pending.len(), 20_000);
    let first = pending[0].clone();
    let last = pending[19_999].clone();

    let started = std::time::Instant::now();
    let mut model = model(pending);
    let elapsed = started.elapsed();

    assert_eq!(model.len(), 20_000);
    while model.next_page() {}
    let approval = model.approve().unwrap();
    assert_eq!(approval.first(), Some(&first));
    assert_eq!(approval.last(), Some(&last));
    assert!(elapsed < std::time::Duration::from_secs(1), "{elapsed:?}");
}

#[test]
fn a_json_backslash_pair_is_not_split_across_rows() {
    // 63 bytes, then a typed `\u{202E}` that JSON writes with a doubled backslash.
    let typed = serde_json::Value::String(format!("{}\\u{{202E}}", "a".repeat(62))).to_string();
    let real = serde_json::Value::String(format!("{}\u{202E}", "a".repeat(62))).to_string();
    let (typed, real) = (split_rows(&typed), split_rows(&real));
    assert!(typed.iter().all(|row| !row.ends_with('\\')), "{typed:?}");
    assert_eq!(typed[0], format!("\"{}", "a".repeat(62)));
    assert_eq!(typed[1], r#"\\u{202E}""#);
    assert_eq!(real[1], r#"\u{202E}""#);
    assert_ne!(typed[1], real[1]);
}

#[test]
fn split_rows_with_backslashes_keep_pairs_whole_and_the_bound() {
    let text: String = [
        "a",
        "\\",
        "\\",
        "\u{E9}",
        "\\",
        "\u{1F600}",
        "\"",
        "bc",
        "\\",
        "n",
    ]
    .iter()
    .cycle()
    .take(20_000)
    .copied()
    .collect::<String>()
        + "z";
    let rows = split_rows(&text);
    assert_eq!(rows.concat(), visible(&text));
    for row in rows.iter().take(rows.len() - 1) {
        assert!(row.len() <= ROW_CHARS);
        let trailing = row.len() - row.trim_end_matches('\\').len();
        assert_eq!(trailing % 2, 0, "{row}");
    }
    assert!(rows.last().is_some_and(|row| row.len() <= ROW_CHARS));
}

/// The change `keymap_exec_changes` gives for one binding of `action` (JSON).
fn keymap(action: &str) -> (String, ExecChange) {
    let remote = format!(r#"[{{"bindings":{{"a":{action}}}}}]"#);
    let mut found = crate::classify::keymap_exec_changes("[]", &remote).unwrap();
    assert_eq!(found.len(), 1);
    ("keymap.json".to_string(), found.remove(0))
}

#[test]
fn a_nested_keymap_action_counts_as_cut_and_a_plain_one_does_not() {
    let nested = model(vec![keymap(
        r#"["action::Sequence",[["terminal::SendText","x"]]]"#,
    )]);
    let row = &nested.rows()[0];
    assert!(
        row.remote
            .as_deref()
            .is_some_and(|text| text.starts_with("[terminal::SendText] "))
    );
    assert!(row.cut);
    assert!(!nested.can_apply());

    let plain = model(vec![keymap(r#"["terminal::SendText","x"]"#)]);
    assert!(!plain.rows()[0].cut);
    assert!(plain.can_apply());
}

const OLD: &str = r#"{"theme":"A"}"#;
const SHELL: &str = r#"{"theme":"A","terminal":{"shell":{"program":"/bin/zsh"}}}"#;

#[gpui::test]
async fn the_runtime_takes_what_the_model_approves(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[(FILE, SHELL)], 3));
    world.write_config(FILE, OLD);
    world.store_state(&bases(&[(FILE, OLD)]));
    world.store_token();
    world.store_key();
    let sync = start(cx, &world, true);
    cx.run_until_parked();
    assert_eq!(world.events(), [S, T, U, K]);
    sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();

    let pending = sync.read_with(cx, |sync, _| sync.pending_exec());
    let model = model(pending);
    assert_eq!(model.rows().len(), 1);
    assert_eq!(model.rows()[0].path, "terminal.shell");
    assert_eq!(model.files(), [FILE]);
    // Nothing is written until the approval and a run.
    assert_eq!(world.read_config(FILE).as_deref(), Some(OLD));

    let approval = model.approve().unwrap();
    let recorded = sync.update(cx, |sync, _| sync.approve_exec(approval));
    assert_eq!(recorded, model.len());
    sync.update(cx, |sync, cx| sync.sync_now(cx));
    cx.run_until_parked();
    assert!(sync.read_with(cx, |sync, _| sync.pending_exec().is_empty()));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&world.read_config(FILE).unwrap()).unwrap(),
        serde_json::from_str::<serde_json::Value>(SHELL).unwrap()
    );
}

#[test]
fn mark_opened_is_open_row_without_the_rows() {
    let mut pending = changes(25);
    pending[20] = cut();
    let mut model = model(pending);
    assert_eq!(model.row_flags(0), Some((false, false)));
    assert_eq!(model.row_flags(20), None, "a page holds 20 rows");

    // Nothing is marked for a row that is not on the page.
    assert!(!model.mark_opened(20));
    assert!(!model.mark_opened(usize::MAX));
    assert_eq!(model.unopened(), 1);

    assert!(model.next_page());
    assert_eq!(model.row_flags(0), Some((true, false)));
    assert!(model.mark_opened(0));
    assert_eq!(model.row_flags(0), Some((true, true)));
    assert_eq!(model.unopened(), 0);
    assert!(model.rows()[0].opened);
}

#[test]
fn a_removed_value_cannot_be_marked_opened() {
    let found = exec_changes(r#"{"proxy":"http://a"}"#, "{}").unwrap();
    let mut model = model(vec![(FILE.to_string(), found[0].clone())]);
    assert!(!model.mark_opened(0));
    assert_eq!(model.row_flags(0), Some((false, false)));
}

/// The rows `FullText` makes (where they start, escaped when asked for) are the rows `split_rows`
/// builds whole, for every shape of text that moves a row boundary.
#[test]
fn full_text_rows_are_split_rows() {
    let mut cases: Vec<String> = vec![
        String::new(),
        "\\".into(),
        "a\\".into(),
        "\\\\\\".into(),
        "\u{1F600}".into(),
        "\u{10FFFF}".into(),
        "\u{0}".into(),
    ];
    // Every offset where an escape, a surrogate-range-free astral character or a backslash
    // pair meets the 64-byte limit.
    for pad in 40..70 {
        for tail in [
            "\u{202E}",
            "\u{E9}",
            "\u{1F600}",
            "\u{10FFFF}",
            "\\n",
            "\\\\",
            "\\\u{202E}",
            "\\u{202E}",
            "\n",
            "\\",
        ] {
            cases.push(format!("{}{tail}{tail}b", "a".repeat(pad)));
            cases.push(format!("{}{tail}", "\\".repeat(pad)));
        }
    }
    let long: String = [
        "a",
        "\u{E9}",
        "\u{1F600}",
        "\\",
        "\n",
        "\u{200B}",
        "bc",
        "\\\\",
    ]
    .iter()
    .cycle()
    .take(5_001)
    .copied()
    .collect();
    cases.push(long);
    for text in &cases {
        let whole = split_rows(text);
        let lazy = FullText::new(text);
        assert_eq!(lazy.count(), whole.len(), "{text:?}");
        for (ix, row) in whole.iter().enumerate() {
            assert_eq!(
                lazy.row(ix).as_deref(),
                Some(row.as_str()),
                "{text:?} row {ix}"
            );
        }
        assert_eq!(lazy.row(whole.len()), None);
        let put_together: String = (0..lazy.count()).filter_map(|ix| lazy.row(ix)).collect();
        assert_eq!(put_together, visible(text));
    }
}

#[test]
fn opening_marks_nothing_and_mark_opened_does() {
    let mut model = model(vec![cut()]);
    let opened = model.open(0).expect("the change is cut");
    assert!(opened.remote.is_some());
    assert_eq!(model.row_flags(0), Some((true, false)));
    assert!(model.mark_opened(0));
    assert_eq!(model.row_flags(0), Some((true, true)));
}
