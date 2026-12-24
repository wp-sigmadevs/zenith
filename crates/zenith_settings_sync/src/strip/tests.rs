use super::*;
use crate::jsonc;

fn strip(text: &str) -> Stripped {
    let stripped = strip_settings(text).unwrap();
    assert!(jsonc::parse(&stripped.text).is_ok(), "{}", stripped.text);
    stripped
}

fn refused(path: &str) -> StripError {
    StripError::RefusedSecret(path.to_string())
}

#[test]
fn env_is_stripped_and_comments_and_command_stay() {
    let text = "{\"theme\":\"One Dark\", // c\n \"context_servers\":{\"db\":{\"command\":\"npx\",\"args\":[\"x\"],\"env\":{\"PGPASSWORD\":\"hunter2\"}}}}";
    let stripped = strip(text);
    assert_eq!(
        stripped.text,
        "{\"theme\":\"One Dark\", // c\n \"context_servers\":{\"db\":{\"command\":\"npx\",\"args\":[\"x\"]}}}"
    );
    assert!(!stripped.text.contains("hunter2"));
    assert_eq!(
        stripped.dropped,
        [Dropped {
            path: "context_servers.db.env".into(),
            class: FieldClass::Secret
        }]
    );
    assert_eq!(strip(&stripped.text).text, stripped.text);
}

#[test]
fn secret_path_and_name_rows() {
    let cases = [
        (
            r#"{"language_models":{"openai":{"api_url":"https://x","api_key":"sk-123"}}}"#,
            r#"{"language_models":{"openai":{"api_url":"https://x"}}}"#,
        ),
        (
            r#"{"lsp":{"intelephense":{"initialization_options":{"licenceKey":"ABC"}}}}"#,
            r#"{"lsp":{"intelephense":{"initialization_options":{}}}}"#,
        ),
        (
            r#"{"terminal":{"shell":{"program":"zsh"},"env":{"A":"1"}}}"#,
            r#"{"terminal":{"shell":{"program":"zsh"}}}"#,
        ),
        (
            r#"{"context_servers":{"r":{"url":"https://h.io/mcp","headers":{"Authorization":"Bearer z"},"oauth":{"client_id":"c","client_secret":"s"}}}}"#,
            r#"{"context_servers":{"r":{"url":"https://h.io/mcp"}}}"#,
        ),
        (
            r#"{"language_models":{"lmstudio":{"custom_headers":{"X-K":"v"}}}}"#,
            r#"{"language_models":{"lmstudio":{}}}"#,
        ),
        (r#"{"terminal":{"env":{"A":"1"},}}"#, r#"{"terminal":{}}"#),
        (
            r#"{"agent_servers":{"x":{"env":{"K":"v"},"command":"c"}}}"#,
            r#"{"agent_servers":{"x":{"command":"c"}}}"#,
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(strip(input).text, expected, "{input}");
    }
}

#[test]
fn machine_local_rows() {
    let cases = [
        (
            r#"{"lsp":{"phpactor":{"binary":{"path":"/opt/homebrew/bin/phpactor"}}}}"#,
            r#"{"lsp":{"phpactor":{}}}"#,
        ),
        (
            r#"{"zenith":{"sync":{"enabled":true},"php_tools":{"php_binary":"/usr/bin/php"},"look":{"enabled":true}}}"#,
            r#"{"zenith":{"php_tools":{},"look":{"enabled":true}}}"#,
        ),
        (r#"{"ssh_connections":[{"host":"h"}]}"#, r#"{}"#),
        (r#"{"wsl_connections":[]}"#, r#"{}"#),
        (r#"{"dev_container_connections":[]}"#, r#"{}"#),
        (r#"{"node":{"path":"/n"}}"#, r#"{}"#),
        (r#"{"journal":{"path":"~/j"}}"#, r#"{"journal":{}}"#),
        (
            r#"{"terminal":{"working_directory":"x","detect_venv":{}}}"#,
            r#"{"terminal":{}}"#,
        ),
        (
            r#"{"dap":{"d":{"env":{"A":"1"}}},"theme":"x"}"#,
            r#"{"dap":{"d":{}},"theme":"x"}"#,
        ),
        (
            r#"{"dap":{"d":{"binary":{"path":"/x"},"args":[]}}}"#,
            r#"{"dap":{"d":{"args":[]}}}"#,
        ),
    ];
    for (input, expected) in cases {
        let stripped = strip(input);
        assert_eq!(stripped.text, expected, "{input}");
        assert!(!stripped.dropped.is_empty());
    }
    let dropped = strip(r#"{"node":{"path":"/n"},"zenith":{"sync":{}}}"#).dropped;
    assert_eq!(
        dropped,
        [
            Dropped {
                path: "node".into(),
                class: FieldClass::MachineLocal
            },
            Dropped {
                path: "zenith.sync".into(),
                class: FieldClass::MachineLocal
            },
        ]
    );
}

#[test]
fn duplicate_keys_are_refused() {
    let text = r#"{"x":{"token":"S"},"x":{"token":"S"}}"#;
    assert_eq!(
        strip_settings(text).unwrap_err(),
        StripError::DuplicateKey("x".into())
    );
}

#[test]
fn rescan_refuses_a_secret_the_strip_missed() {
    let text = r#"{"theme":"a","token":"S"}"#;
    assert_eq!(strip_inner(text, false).unwrap_err(), refused("token"));
    assert_eq!(strip_inner(text, true).unwrap().text, r#"{"theme":"a"}"#);
}

#[test]
fn unparseable_text_is_an_error() {
    assert!(matches!(
        strip_settings("{\"a\":"),
        Err(StripError::Malformed { .. })
    ));
}

#[test]
fn a_secret_in_a_line_or_block_comment_is_dropped() {
    let stripped = strip("{\"theme\":\"X\" // \"api_key\": \"sk-abc\"\n}");
    assert_eq!(stripped.text, "{\"theme\":\"X\" \n}");
    assert_eq!(strip("{\"a\":1 /* token: ghp_x */}").text, "{\"a\":1 }");
    assert_eq!(strip("// c\n{\"a\":1}").text, "// c\n{\"a\":1}");
}

#[test]
fn value_scan_refuses_args_urls_and_queries() {
    let args =
        r#"{"context_servers":{"gh":{"command":"npx","args":["srv","--api-key","abc123"]}}}"#;
    assert_eq!(
        strip_settings(args).unwrap_err(),
        refused("context_servers.gh.args")
    );
    let userinfo = r#"{"context_servers":{"r":{"url":"https://u:p@h.io/mcp"}}}"#;
    assert_eq!(
        strip_settings(userinfo).unwrap_err(),
        refused("context_servers.r.url")
    );
    let query = r#"{"context_servers":{"r":{"url":"https://h.io/mcp?access_token=z"}}}"#;
    assert_eq!(
        strip_settings(query).unwrap_err(),
        refused("context_servers.r.url")
    );
}

#[test]
fn escaped_and_array_values_are_scanned_decoded() {
    assert_eq!(
        strip_settings(r#"{"a":"sk-abc"}"#).unwrap_err(),
        refused("a")
    );
    assert_eq!(
        strip_settings(r#"{"a":["x","ghp_abc"]}"#).unwrap_err(),
        refused("a")
    );
    assert_eq!(
        strip_settings(r#"{"a":{"ghp_abcdef":1}}"#).unwrap_err(),
        refused("a.<key>")
    );
}

#[test]
fn secrets_inside_stripped_keys_do_not_refuse_the_file() {
    let stripped = strip(r#"{"terminal":{"env":{"A":"ghp_abc"}},"theme":"x"}"#);
    assert_eq!(stripped.text, r#"{"terminal":{},"theme":"x"}"#);
}

#[test]
fn skip_is_not_a_secret() {
    let text = r#"{"note":"skip-this"}"#;
    assert_eq!(strip(text).text, text);
}

#[test]
fn errors_never_carry_control_characters_or_the_value() {
    let err = strip_settings("{\"a\\nb\\u001b[31m\": \"sk-LEAK\"}").unwrap_err();
    assert_eq!(err, refused("a?b?[31m"));
    let message = err.to_string();
    assert!(!message.contains("LEAK"));
    assert!(!message.chars().any(char::is_control));
    let long = format!("{{\"{}\": \"sk-x\"}}", "k".repeat(500));
    match strip_settings(&long).unwrap_err() {
        StripError::RefusedSecret(path) => assert_eq!(path.chars().count(), 120),
        other => panic!("{other:?}"),
    }
}

#[test]
fn oversize_file_is_too_large() {
    let text = format!("{{\"a\":\"{}\"}}", "a".repeat(crate::files::MAX_FILE_BYTES));
    assert_eq!(strip_settings(&text).unwrap_err(), StripError::TooLarge);
}

#[test]
fn other_json_files_keep_secret_looking_keys_but_are_value_scanned() {
    let theme = r##"{"token":"x","style":{"color":"#f00"}}"##;
    assert_eq!(check_json_file(theme).unwrap().text, theme);
    assert_eq!(
        check_json_file(r#"[{"bindings":{"a":["terminal::SendText","ghp_x1"]}}]"#).unwrap_err(),
        refused("bindings.a")
    );
    assert_eq!(
        check_json_file("{\"a\":1 // sk-abc\n}").unwrap().text,
        "{\"a\":1 \n}"
    );
}

#[test]
fn templates_are_value_scanned_as_raw_text() {
    let ok = "<?php\nclass {{name}} {}\n";
    assert_eq!(check_template(ok).unwrap().text, ok);
    assert_eq!(
        check_template("$k = 'AKIAIOSFODNN7EXAMPLE';").unwrap_err(),
        refused("template")
    );
    let big = "a".repeat(crate::files::MAX_FILE_BYTES + 1);
    assert_eq!(check_template(&big).unwrap_err(), StripError::TooLarge);
}

#[test]
fn prepare_for_push_dispatches_on_the_path() {
    assert_eq!(
        prepare_for_push(
            "snippets/php.json",
            r#"{"x":{"body":"use ghp_0123456789abcdef"}}"#
        )
        .unwrap_err(),
        refused("x.body")
    );
    assert_eq!(
        prepare_for_push("tasks.json", "{}").unwrap_err(),
        StripError::Path(PathError::NotAllowed)
    );
    assert_eq!(
        prepare_for_push("settings.json", r#"{"node":{}}"#)
            .unwrap()
            .text,
        "{}"
    );
    assert_eq!(
        prepare_for_push("templates/PHP Class.php", "AKIAIOSFODNN7EXAMPLE").unwrap_err(),
        refused("template")
    );
    assert_eq!(prepare_for_push("keymap.json", "[]").unwrap().text, "[]");
}

#[test]
fn a_secret_in_a_key_is_not_echoed_in_the_error_path() {
    assert_eq!(
        strip_settings(r#"{"ghp_abcdef":1,"ghp_abcdef":2}"#).unwrap_err(),
        StripError::DuplicateKey("<key>".into())
    );
    assert_eq!(
        strip_settings(r#"{"ghp_abcdef":{"x":"sk-1"}}"#).unwrap_err(),
        refused("<key>")
    );
    assert_eq!(
        safe_path(&["a".into(), "ghp_abcdef".into(), "b".into()]),
        "a.<key>.b"
    );
}

#[test]
fn display_path_keeps_characters_but_hides_secret_keys() {
    // `safe_path` shows `?` for any odd character; the exec confirm escapes the real one.
    let path = ["a".into(), "caf\u{e9}".into(), "ghp_abcdef".into()];
    assert_eq!(display_path(&path), "a.caf\u{e9}.<key>");
    assert_eq!(safe_path(&path), "a.caf?.<key>");
}

#[test]
fn display_path_is_not_cut() {
    // `safe_path` stops at 120 characters; the exec confirm wraps instead, so nothing is hidden.
    let long = "k".repeat(300);
    let path = ["a".to_string(), long.clone()];
    assert_eq!(display_path(&path), format!("a.{long}"));
    assert_eq!(safe_path(&path).chars().count(), 120);
}

#[test]
fn display_path_tells_a_dotted_key_from_a_nested_one() {
    let nested = ["a".to_string(), "b".to_string()];
    let dotted = ["a.b".to_string()];
    assert_eq!(display_path(&nested), "a.b");
    assert_eq!(display_path(&dotted), "\"a.b\"");
    assert_ne!(display_path(&nested), display_path(&dotted));
    assert_eq!(display_path(&["".to_string(), "x".to_string()]), "\"\".x");
}

#[test]
fn display_path_doubles_a_backslash_and_a_quote() {
    // A typed `\u{202E}` must not read as the escape the exec confirm writes for U+202E.
    assert_eq!(display_path(&[r"a\u{202E}".to_string()]), r"a\\u{202E}");
    assert_ne!(
        display_path(&["\\".to_string()]),
        display_path(&["\\\\".to_string()])
    );
    // A literal `""` is not an empty key, and a quoted dotted key cannot be imitated.
    assert_ne!(
        display_path(&["\"\"".to_string()]),
        display_path(&["".to_string()])
    );
    assert_ne!(
        display_path(&["\"a.b\"".to_string()]),
        display_path(&["a.b".to_string()])
    );
}

#[test]
fn block_comment_opener_star_does_not_close_it() {
    // serde_json_lenient closes `/*/` at once, so `"api_key"` would be live there.
    let hidden = "{\"a\":1,/*/ \"api_key\":\"S\" /**/}";
    assert!(matches!(
        strip_settings(hidden),
        Err(StripError::Malformed { .. })
    ));
    assert!(matches!(
        check_json_file(hidden),
        Err(StripError::Malformed { .. })
    ));
}

#[test]
fn override_keys_and_profiles_get_the_same_rules() {
    let cases = [
        (
            r#"{"macos":{"terminal":{"env":{"A":"1"}}}}"#,
            r#"{"macos":{"terminal":{}}}"#,
        ),
        (
            r#"{"linux":{"context_servers":{"s":{"env":{"A":"1"},"headers":{"H":"1"},"oauth":{"x":1}}}}}"#,
            r#"{"linux":{"context_servers":{"s":{}}}}"#,
        ),
        (
            r#"{"windows":{"zenith":{"sync":{"enabled":true}}}}"#,
            r#"{"windows":{"zenith":{}}}"#,
        ),
        (r#"{"dev":{"node":{"path":"/n"}}}"#, r#"{"dev":{}}"#),
        (r#"{"nightly":{"ssh_connections":[]}}"#, r#"{"nightly":{}}"#),
        (
            r#"{"preview":{"language_models":{"o":{"api_key":"k"}}}}"#,
            r#"{"preview":{"language_models":{"o":{}}}}"#,
        ),
        (
            r#"{"stable":{"terminal":{"working_directory":"/w"}}}"#,
            r#"{"stable":{"terminal":{}}}"#,
        ),
        (
            r#"{"profiles":{"p":{"settings":{"terminal":{"env":{"A":"1"}}}}}}"#,
            r#"{"profiles":{"p":{"settings":{"terminal":{}}}}}"#,
        ),
        (
            r#"{"profiles":{"p":{"settings":{"macos":{"zenith":{"sync":{}}}}}}}"#,
            r#"{"profiles":{"p":{"settings":{"macos":{"zenith":{}}}}}}"#,
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(strip(input).text, expected, "{input}");
    }
    // Only a leading key is an override: `x.macos.terminal.env` is nothing special.
    let text = r#"{"x":{"macos":{"terminal":{"env":{"A":"1"}}}}}"#;
    assert_eq!(strip(text).text, text);
}

#[test]
fn real_secret_strings_and_a_secret_named_number_are_handled() {
    assert_eq!(
        strip_settings(r#"{"a":"sk-abcdef"}"#).unwrap_err(),
        refused("a")
    );
    assert_eq!(
        strip_settings("{\"a\":\"x\\nsk-abcdef\"}").unwrap_err(),
        refused("a")
    );
    assert_eq!(strip(r#"{"api_key":1}"#).text, "{}");
}

#[test]
fn env_style_and_header_args_refuse_the_file() {
    for args in [
        r#"["-e","API_KEY=x"]"#,
        r#"["PGPASSWORD=x"]"#,
        r#"["--github-token","x"]"#,
        r#"["--header","Authorization: Bearer x"]"#,
    ] {
        let text = format!(r#"{{"context_servers":{{"s":{{"args":{args}}}}}}}"#);
        assert_eq!(
            strip_settings(&text).unwrap_err(),
            refused("context_servers.s.args"),
            "{args}"
        );
    }
}

// `hidden_added`: a secret or machine-local member that `after` adds or changes against `before`.

const ENV_A1: &str = r#"{"terminal":{"env":{"A":"1"}}}"#;

#[test]
fn s1_hidden_added_is_none_for_the_same_text() {
    assert_eq!(hidden_added(ENV_A1, ENV_A1), Ok(None));
}

#[test]
fn s2_hidden_added_names_a_new_hidden_member() {
    assert_eq!(
        hidden_added("{}", ENV_A1),
        Ok(Some("terminal.env".to_string()))
    );
}

#[test]
fn s3_hidden_added_names_a_changed_hidden_value() {
    assert_eq!(
        hidden_added(ENV_A1, r#"{"terminal":{"env":{"A":"2"}}}"#),
        Ok(Some("terminal.env".to_string()))
    );
}

#[test]
fn s4_hidden_added_allows_a_removal() {
    assert_eq!(hidden_added(ENV_A1, "{}"), Ok(None));
}

#[test]
fn s5_hidden_added_names_a_secret_by_name_rule() {
    assert_eq!(
        hidden_added("{}", r#"{"x":{"my_password":"p"}}"#),
        Ok(Some("x.my_password".to_string()))
    );
}

#[test]
fn s6_hidden_added_refuses_a_duplicate_key() {
    assert_eq!(
        hidden_added("{}", r#"{"a":1,"a":2}"#),
        Err(StripError::DuplicateKey("a".to_string()))
    );
    assert_eq!(
        hidden_added(r#"{"a":1,"a":2}"#, "{}"),
        Err(StripError::DuplicateKey("a".to_string()))
    );
}
