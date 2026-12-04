use super::*;
use crate::files::MAX_FILE_BYTES;

fn members(value: &Value) -> &[Member] {
    match value {
        Value::Object(members) => members,
        other => panic!("not an object: {other:?}"),
    }
}

#[test]
fn parses_values_comments_and_trailing_commas() {
    let text = "{\"a\": 1, // c\n \"b\": [true, null, \"x\",], /* d */ \"c\": {},}";
    let parsed = parse(text).unwrap();
    let root = members(&parsed.root);
    assert_eq!(root.len(), 3);
    assert_eq!(
        to_json(&parsed.root),
        serde_json::json!({"a": 1, "b": [true, null, "x"], "c": {}})
    );
    let comments: Vec<&str> = parsed
        .comments
        .iter()
        .map(|c| &text[c.start..c.end])
        .collect();
    assert_eq!(comments, ["// c", "/* d */"]);
}

#[test]
fn member_spans_cover_key_to_value_and_the_comma() {
    let text = "{ \"a\": 1 , \"b\":\"x\" }";
    let parsed = parse(text).unwrap();
    let root = members(&parsed.root);
    assert_eq!(&text[root[0].start..root[0].end], "\"a\": 1");
    assert_eq!(root[0].comma.map(|c| &text[c..c + 1]), Some(","));
    assert_eq!(&text[root[1].start..root[1].end], "\"b\":\"x\"");
    assert_eq!(root[1].comma, None);
}

#[test]
fn string_escapes_are_decoded() {
    let parsed =
        parse(r#"{"k\u0073": "\u0073k-\n\"\\\/\u00e9", "\ud83d\ude00": "\ud800x"}"#).unwrap();
    let root = members(&parsed.root);
    assert_eq!(root[0].key, "ks");
    assert_eq!(root[0].value, Value::Str("sk-\n\"\\/é".into()));
    assert_eq!(root[1].key, "\u{1F600}");
    assert_eq!(root[1].value, Value::Str("\u{FFFD}x".into()));
}

#[test]
fn hostile_or_broken_text_is_an_error_not_a_panic() {
    for text in [
        "",
        "{",
        "{\"a\":",
        "{\"a\":}",
        "{\"a\" 1}",
        "{,}",
        "{\"a\":1 \"b\":2}",
        "{} x",
        "[1 2]",
        "sk-abc",
        "{\"a\": sk-abc}",
        "{\"a\": 01x}",
        "\"unterminated",
        "\"bad \\q escape\"",
        "\"\\u12\"",
        "/* open",
        "{\"a\":1}/",
        "{'a':1}",
    ] {
        assert!(
            matches!(parse(text), Err(StripError::Malformed { .. })),
            "{text:?}"
        );
    }
}

#[test]
fn error_reports_a_position_and_never_the_input() {
    let err = parse("{\n  \"api_key\": sk-LEAK}").unwrap_err();
    assert_eq!(
        err,
        StripError::Malformed {
            line: 2,
            column: 14
        }
    );
    assert!(!err.to_string().contains("LEAK"));
    assert!(!err.to_string().contains("api_key"));
}

#[test]
fn nesting_over_the_limit_is_refused_without_overflowing_the_stack() {
    let ok = format!("{}{}", "[".repeat(64), "]".repeat(64));
    assert!(parse(&ok).is_ok());
    let deep = format!("{}{}", "[".repeat(65), "]".repeat(65));
    assert_eq!(parse(&deep).unwrap_err(), StripError::TooDeep);
    assert_eq!(
        parse(&"[".repeat(200_000)).unwrap_err(),
        StripError::TooDeep
    );
    let deep_obj = format!("{}1{}", "{\"a\":".repeat(65), "}".repeat(65));
    assert_eq!(parse(&deep_obj).unwrap_err(), StripError::TooDeep);
}

#[test]
fn input_over_the_cap_is_too_large_before_parsing() {
    let at_cap = format!("\"{}\"", "a".repeat(MAX_FILE_BYTES - 2));
    assert!(parse(&at_cap).is_ok());
    let over = format!("\"{}\"", "a".repeat(MAX_FILE_BYTES - 1));
    assert_eq!(parse(&over).unwrap_err(), StripError::TooLarge);
}

#[test]
fn multibyte_text_keeps_spans_on_char_boundaries() {
    let text = "{\"é\": \"日本\", /* ü */ \"b\": 1}";
    let parsed = parse(text).unwrap();
    let root = members(&parsed.root);
    assert_eq!(&text[root[0].start..root[0].end], "\"é\": \"日本\"");
    assert_eq!(&text[root[1].start..root[1].end], "\"b\": 1");
}

#[test]
fn block_comment_whose_body_starts_with_a_slash_is_refused() {
    // serde_json_lenient treats the `*` of `/*` as the `*` of `*/`, so `/*/` is a whole comment
    // there and a comment that runs on here: the two would read different keys.
    for text in ["/*/ 1", "[1,/*/ 2 */ 3]", "{\"a\":1,/*/ \"k\":2 /**/}"] {
        assert!(
            matches!(parse(text), Err(StripError::Malformed { .. })),
            "{text:?}"
        );
    }
    for text in ["/**/ 1", "/***/ 1", "/* / */ 1", "/* a */ 1"] {
        assert!(parse(text).is_ok(), "{text:?}");
    }
}
