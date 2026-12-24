use super::*;

const WRITTEN_AT: &str = "2026-12-15T10:00:00Z";
const MACHINE: &str = "0a1b2c3d";
const SHA_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const SHA_EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// The hash of "abd": a valid hash of other text than "abc".
fn sha_abd() -> String {
    sha256_hex("abd")
}

fn files(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(path, text)| (path.to_string(), text.to_string()))
        .collect()
}

fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

fn build(entries: &[(&str, &str)]) -> Result<Payload, PayloadError> {
    Payload::build(WRITTEN_AT, MACHINE, files(entries), Vec::new())
}

/// One `"path":{"sha256":..,"text":..}` member with the correct hash.
fn member(path: &str, text: &str) -> String {
    member_with_sha(path, &sha256_hex(text), text)
}

fn member_with_sha(path: &str, sha: &str, text: &str) -> String {
    format!(
        "{}:{{\"sha256\":\"{sha}\",\"text\":{}}}",
        serde_json::to_string(path).unwrap(),
        serde_json::to_string(text).unwrap()
    )
}

/// A payload document around `files` members, written by hand so tests can repeat keys.
fn doc(members: &[String]) -> Vec<u8> {
    doc_with(WRITTEN_AT, MACHINE, members, "[]")
}

fn doc_with(written_at: &str, machine: &str, members: &[String], extensions: &str) -> Vec<u8> {
    format!(
        "{{\"written_at\":\"{written_at}\",\"machine\":\"{machine}\",\"files\":{{{}}},\"extensions\":{extensions}}}",
        members.join(",")
    )
    .into_bytes()
}

fn parse_err(bytes: &[u8]) -> PayloadError {
    parse_payload(bytes).unwrap_err()
}

fn is_malformed(err: &PayloadError) -> bool {
    matches!(err, PayloadError::Malformed { .. })
}

#[test]
fn a_built_payload_round_trips() {
    let payload = Payload::build(
        WRITTEN_AT,
        MACHINE,
        files(&[("settings.json", "abc")]),
        ids(&["php", "blade"]),
    )
    .unwrap();
    let bytes = payload.to_bytes().unwrap();
    assert_eq!(parse_payload(&bytes), Ok(payload.clone()));
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains(SHA_ABC), "{text}");
    assert_eq!(payload.text("settings.json"), Some("abc"));
    assert_eq!(payload.text("keymap.json"), None);
    assert_eq!(payload.paths().collect::<Vec<_>>(), ["settings.json"]);
    assert_eq!(payload.extensions(), ["php", "blade"]);
}

#[test]
fn an_empty_file_has_the_empty_sha() {
    let payload = build(&[("snippets/a.json", "")]).unwrap();
    assert_eq!(payload.text("snippets/a.json"), Some(""));
    let text = String::from_utf8(payload.to_bytes().unwrap()).unwrap();
    assert!(text.contains(SHA_EMPTY), "{text}");
    assert_eq!(parse_payload(text.as_bytes()), Ok(payload));
}

#[test]
fn an_empty_files_object_is_valid() {
    // Plan §4.3 does not forbid it (everything may have been deleted on the other machine).
    let payload = parse_payload(&doc(&[])).unwrap();
    assert_eq!(payload.paths().count(), 0);
}

#[test]
fn unknown_missing_and_mistyped_fields_are_malformed() {
    let good = member("settings.json", "abc");
    let cases: Vec<Vec<u8>> = vec![
        // extra top-level field
        format!(
            "{{\"written_at\":\"{WRITTEN_AT}\",\"machine\":\"{MACHINE}\",\"files\":{{}},\"extensions\":[],\"x\":1}}"
        )
        .into_bytes(),
        // extra field on a file
        format!(
            "{{\"written_at\":\"{WRITTEN_AT}\",\"machine\":\"{MACHINE}\",\"files\":{{\"settings.json\":{{\"sha256\":\"{SHA_ABC}\",\"text\":\"abc\",\"mode\":\"0644\"}}}},\"extensions\":[]}}"
        )
        .into_bytes(),
        // `extensions` missing
        format!(
            "{{\"written_at\":\"{WRITTEN_AT}\",\"machine\":\"{MACHINE}\",\"files\":{{{good}}}}}"
        )
        .into_bytes(),
        // `files` as an array
        format!(
            "{{\"written_at\":\"{WRITTEN_AT}\",\"machine\":\"{MACHINE}\",\"files\":[],\"extensions\":[]}}"
        )
        .into_bytes(),
        // not UTF-8
        vec![0xFF],
        // not UTF-8, inside a string value
        [
            b"{\"written_at\":\"2026-12-15T10:00:00Z\",\"machine\":\"0a1b2c3d\",\"files\":{\"settings.json\":{\"sha256\":\"x\",\"text\":\"a".as_slice(),
            &[0xFF],
            b"b\"}},\"extensions\":[]}".as_slice(),
        ]
        .concat(),
        // a repeated top-level field, the first one bad
        format!(
            "{{\"written_at\":\"nope\",\"written_at\":\"{WRITTEN_AT}\",\"machine\":\"{MACHINE}\",\"files\":{{}},\"extensions\":[]}}"
        )
        .into_bytes(),
        // a repeated file field
        format!(
            "{{\"written_at\":\"{WRITTEN_AT}\",\"machine\":\"{MACHINE}\",\"files\":{{\"settings.json\":{{\"sha256\":\"{SHA_ABC}\",\"text\":\"abc\",\"text\":\"abc\"}}}},\"extensions\":[]}}"
        )
        .into_bytes(),
        // null where a value is required
        format!(
            "{{\"written_at\":\"{WRITTEN_AT}\",\"machine\":\"{MACHINE}\",\"files\":null,\"extensions\":[]}}"
        )
        .into_bytes(),
        format!(
            "{{\"written_at\":\"{WRITTEN_AT}\",\"machine\":\"{MACHINE}\",\"files\":{{\"settings.json\":{{\"sha256\":\"{SHA_ABC}\",\"text\":null}}}},\"extensions\":[]}}"
        )
        .into_bytes(),
        format!(
            "{{\"written_at\":\"{WRITTEN_AT}\",\"machine\":\"{MACHINE}\",\"files\":{{\"settings.json\":{{\"sha256\":null,\"text\":\"abc\"}}}},\"extensions\":[]}}"
        )
        .into_bytes(),
        // trailing garbage
        [doc(&[]), b" x".to_vec()].concat(),
    ];
    for case in cases {
        let err = parse_err(&case);
        assert!(
            is_malformed(&err),
            "{err:?} for {}",
            String::from_utf8_lossy(&case)
        );
    }
}

#[test]
fn a_repeated_path_is_a_duplicate() {
    let bytes = doc(&[
        member("settings.json", "abc"),
        member("settings.json", "abc"),
    ]);
    assert_eq!(parse_err(&bytes), PayloadError::DuplicatePath);
}

#[test]
fn paths_that_differ_only_by_case_are_duplicates() {
    let bytes = doc(&[
        member("snippets/A.json", "{}"),
        member("snippets/a.json", "{}"),
    ]);
    assert_eq!(parse_err(&bytes), PayloadError::DuplicatePath);
    // The builder refuses the same pair.
    assert_eq!(
        build(&[("snippets/A.json", "{}"), ("snippets/a.json", "{}")]).unwrap_err(),
        PayloadError::DuplicatePath
    );
}

#[test]
fn a_wrong_or_upper_case_hash_is_a_mismatch() {
    let wrong = doc(&[member_with_sha("settings.json", &sha_abd(), "abc")]);
    assert_eq!(
        parse_err(&wrong),
        PayloadError::ShaMismatch("settings.json".into())
    );
    let upper = doc(&[member_with_sha(
        "settings.json",
        &SHA_ABC.to_ascii_uppercase(),
        "abc",
    )]);
    assert_eq!(
        parse_err(&upper),
        PayloadError::ShaMismatch("settings.json".into())
    );
    let short = doc(&[member_with_sha("settings.json", "", "abc")]);
    assert_eq!(
        parse_err(&short),
        PayloadError::ShaMismatch("settings.json".into())
    );
}

#[test]
fn bad_paths_are_refused_without_being_quoted() {
    for path in [
        "../x",
        "tasks.json",
        "snippets/a/b.json",
        "development_credentials",
    ] {
        let err = parse_err(&doc(&[member(path, "abc")]));
        assert_eq!(err, PayloadError::BadPath, "{path}");
        for text in [err.to_string(), format!("{err:?}")] {
            assert!(!text.contains(path), "{text}");
        }
        assert_eq!(build(&[(path, "abc")]).unwrap_err(), PayloadError::BadPath);
    }
}

#[test]
fn a_bad_path_never_reaches_a_size_or_hash_error() {
    // Those variants carry the path, so it must have passed `check_path` first.
    let big = "a".repeat(MAX_FILE_BYTES + 1);
    let err = parse_err(&doc(&[member("../secret", &big)]));
    assert_eq!(err, PayloadError::BadPath);
    let err = parse_err(&doc(&[member_with_sha("../secret", &sha_abd(), "abc")]));
    assert_eq!(err, PayloadError::BadPath);
    assert!(!err.to_string().contains("secret"));
}

#[test]
fn the_file_count_cap_is_300() {
    let many = |count: usize| -> Vec<String> {
        (0..count)
            .map(|n| member(&format!("snippets/s{n:03}.json"), "{}"))
            .collect()
    };
    assert_eq!(
        parse_payload(&doc(&many(300))).unwrap().paths().count(),
        300
    );
    assert_eq!(parse_err(&doc(&many(301))), PayloadError::TooManyFiles);

    let build_many = |count: usize| {
        let map = (0..count)
            .map(|n| (format!("snippets/s{n:03}.json"), "{}".to_string()))
            .collect();
        Payload::build(WRITTEN_AT, MACHINE, map, Vec::new())
    };
    assert_eq!(build_many(300).unwrap().paths().count(), 300);
    assert_eq!(build_many(301).unwrap_err(), PayloadError::TooManyFiles);
}

#[test]
fn the_per_file_cap_is_262_144_bytes() {
    let at_cap = "a".repeat(262_144);
    let over = "a".repeat(262_145);
    assert!(parse_payload(&doc(&[member("snippets/a.json", &at_cap)])).is_ok());
    assert_eq!(
        parse_err(&doc(&[member("snippets/a.json", &over)])),
        PayloadError::FileTooLarge("snippets/a.json".into())
    );
    assert!(build(&[("snippets/a.json", &at_cap)]).is_ok());
    assert_eq!(
        build(&[("snippets/a.json", &over)]).unwrap_err(),
        PayloadError::FileTooLarge("snippets/a.json".into())
    );
}

#[test]
fn the_input_cap_is_checked_before_parsing() {
    assert!(is_malformed(&parse_err(&vec![b'x'; 737_280])));
    // Over the cap is `TooLarge`, not `Malformed`: the size ran first.
    assert_eq!(parse_err(&vec![b'x'; 737_281]), PayloadError::TooLarge);
}

#[test]
fn extension_lists_are_checked() {
    let with =
        |extensions: Vec<String>| Payload::build(WRITTEN_AT, MACHINE, BTreeMap::new(), extensions);
    let valid_201: Vec<String> = (0..201).map(|n| format!("ext{n}")).collect();
    let valid_200: Vec<String> = valid_201.iter().take(200).cloned().collect();
    for bad in [
        ids(&["PHP"]),
        ids(&["../x"]),
        valid_201,
        ids(&["php", "php"]),
    ] {
        assert_eq!(with(bad.clone()).unwrap_err(), PayloadError::BadExtensions);
        let json = serde_json::to_string(&bad).unwrap();
        assert_eq!(
            parse_err(&doc_with(WRITTEN_AT, MACHINE, &[], &json)),
            PayloadError::BadExtensions
        );
    }
    assert!(with(Vec::new()).is_ok());
    assert_eq!(with(valid_200).unwrap().extensions().len(), 200);
}

#[test]
fn written_at_must_be_exact_utc_rfc3339() {
    for bad in [
        "2026-12-15 10:00:00",
        "2026-12-15T10:00:00+00:00",
        "",
        "2026-12-15T10:00:00z",
        "2026-12-15T10:00:00.000Z",
        "2026-13-15T10:00:00Z",
        "2026-02-30T10:00:00Z",
        "2026-12-15T24:00:00Z",
        "2026-12-15T10:60:00Z",
        "2026-12-15T10:00:60Z",
        "2026-12-00T10:00:00Z",
        "2026-00-15T10:00:00Z",
        "2026-04-31T10:00:00Z",
        // 20 bytes with a non-digit where a digit belongs; `1:` would read as 10 if unchecked
        "2026-1a-15T10:00:00Z",
        "2026-12-1:T10:00:00Z",
        "+026-12-15T10:00:00Z",
    ] {
        let err = parse_err(&doc_with(bad, MACHINE, &[], "[]"));
        assert_eq!(err, PayloadError::BadField("written_at"), "{bad:?}");
        assert_eq!(
            Payload::build(bad, MACHINE, BTreeMap::new(), Vec::new()).unwrap_err(),
            PayloadError::BadField("written_at"),
            "{bad:?}"
        );
    }
    for good in ["2024-02-29T23:59:59Z", "2000-02-29T00:00:00Z"] {
        assert!(
            parse_payload(&doc_with(good, MACHINE, &[], "[]")).is_ok(),
            "{good}"
        );
    }
    for bad in ["2025-02-29T00:00:00Z", "1900-02-29T00:00:00Z"] {
        assert_eq!(
            parse_err(&doc_with(bad, MACHINE, &[], "[]")),
            PayloadError::BadField("written_at"),
            "{bad}"
        );
    }
}

#[test]
fn machine_is_exactly_eight_lowercase_hex_characters() {
    for bad in ["0A1B2C3D", "0a1b2c3", "0a1b2c3d9", "", "0a1b2c3g"] {
        let err = parse_err(&doc_with(WRITTEN_AT, bad, &[], "[]"));
        assert_eq!(err, PayloadError::BadField("machine"), "{bad:?}");
        assert_eq!(
            Payload::build(WRITTEN_AT, bad, BTreeMap::new(), Vec::new()).unwrap_err(),
            PayloadError::BadField("machine"),
            "{bad:?}"
        );
    }
}

#[test]
fn the_builder_refuses_what_would_not_parse_back() {
    let text = "a".repeat(262_144);
    assert_eq!(
        build(&[
            ("snippets/a.json", &text),
            ("snippets/b.json", &text),
            ("snippets/c.json", &text),
        ])
        .unwrap_err(),
        PayloadError::TooLarge
    );
    // Two files fit, and what the builder makes parses back.
    let two = build(&[("snippets/a.json", &text), ("snippets/b.json", &text)]).unwrap();
    assert_eq!(parse_payload(&two.to_bytes().unwrap()), Ok(two));
}

#[test]
fn debug_prints_lengths_never_file_text() {
    let payload = build(&[("settings.json", "SENTINEL-abc")]).unwrap();
    for text in [format!("{payload:?}"), format!("{payload:#?}")] {
        assert!(!text.contains("SENTINEL"), "{text}");
        assert!(!text.contains("settings.json"), "{text}");
        assert!(text.contains("12"), "{text}");
    }
}

#[test]
fn malformed_errors_carry_no_remote_text() {
    let err = parse_err(b"{\"\\nvisit https://evil.example\":0}");
    assert!(is_malformed(&err), "{err:?}");
    for text in [err.to_string(), format!("{err:?}")] {
        assert!(!text.contains("evil"), "{text}");
        assert!(!text.contains('\n'), "{text}");
    }
}

#[test]
fn written_at_makes_text_that_a_payload_accepts() {
    let now = DateTime::from_timestamp(1_797_336_245, 0).unwrap();
    assert_eq!(written_at(now), "2026-12-15T12:04:05Z");
    assert!(Payload::build(&written_at(now), "0123abcd", BTreeMap::new(), vec![]).is_ok());
}

#[test]
fn written_at_text_is_the_saved_date() {
    assert_eq!(
        build(&[]).unwrap().written_at_text().as_deref(),
        Some(WRITTEN_AT)
    );
    let parsed = parse_payload(&build(&[]).unwrap().to_bytes().unwrap()).unwrap();
    assert_eq!(parsed.written_at_text().as_deref(), Some(WRITTEN_AT));
}

#[test]
fn written_at_text_gives_nothing_that_is_not_printable_ascii() {
    let payload = build(&[]).unwrap();
    let long = "1".repeat(33);
    for text in [
        "2026-12-15\n10:00:00Z",
        "2026-12-15\u{202E}10:00:00Z",
        "2026-12-15\u{200B}10:00:00Z",
        "\u{FF12}\u{FF10}",
        "x\u{7f}",
        "",
        long.as_str(),
    ] {
        let hostile = Payload {
            written_at: text.to_string(),
            ..payload.clone()
        };
        assert_eq!(hostile.written_at_text(), None, "{text:?}");
        assert_eq!(printable_ascii(text), None, "{text:?}");
    }
    assert_eq!(printable_ascii(&"1".repeat(32)), Some("1".repeat(32)));
    assert_eq!(printable_ascii(" ~"), Some(" ~".to_string()));
}

#[test]
fn a_date_with_control_or_non_ascii_characters_never_parses() {
    for date in ["2026-12-15\n10:00:00Z", "2026-12-15T10:00:00\u{200B}", ""] {
        let json = format!(
            "{{\"written_at\":{},\"machine\":\"{MACHINE}\",\"files\":{{}},\"extensions\":[]}}",
            serde_json::to_string(date).unwrap()
        );
        assert_eq!(
            parse_err(json.as_bytes()),
            PayloadError::BadField("written_at"),
            "{date:?}"
        );
    }
}
