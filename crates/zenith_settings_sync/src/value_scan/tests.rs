use super::*;

#[test]
fn token_prefixes_at_a_word_start_hit() {
    for text in [
        "sk-abc",
        "Bearer sk-abc",
        "ghp_0123456789abcdef",
        "gho_x",
        "ghu_x",
        "ghs_x",
        "github_pat_11AAA",
        "xoxb-123",
        "xoxa-1",
        "xoxp-1",
        "xoxr-1",
        "xoxs-1",
        "AKIAIOSFODNN7EXAMPLE",
        "AIzaSyA-123",
        "glpat-abc",
        "-----BEGIN PRIVATE KEY-----",
        "key=sk-abc",
    ] {
        assert!(text_has_secret(text), "{text}");
    }
}

#[test]
fn prefix_inside_a_word_is_not_a_hit() {
    for text in [
        "skip-this",
        "risk-free",
        "task-1",
        "desk-lamp",
        "xoxc-1",
        "One Dark",
        "",
    ] {
        assert!(!text_has_secret(text), "{text}");
    }
}

#[test]
fn url_userinfo_with_a_password_hits() {
    assert!(text_has_secret("https://u:p@h.io/mcp"));
    assert!(text_has_secret("redis://:secret@host:6379"));
    assert!(text_has_secret("see \"https://u:p@h.io\" now"));
}

#[test]
fn url_without_a_password_is_clean() {
    assert!(!text_has_secret("https://h.io/mcp"));
    assert!(!text_has_secret("ssh://git@github.com/x/y"));
    assert!(!text_has_secret("https://u:@h.io"));
    assert!(!text_has_secret("https://h.io/a@b:c"));
}

#[test]
fn url_query_and_fragment_with_a_secret_name_hit() {
    assert!(text_has_secret("https://h.io/mcp?access_token=z"));
    assert!(text_has_secret("https://h.io/mcp?a=1&api_key=z"));
    assert!(text_has_secret("https://h.io/cb#access_token=z"));
    assert!(text_has_secret("https://h.io/x?user%5Bpassword%5D=z"));
}

#[test]
fn url_query_with_ordinary_names_is_clean() {
    assert!(!text_has_secret("https://h.io/x?page=2&q=token"));
    assert!(!text_has_secret("https://h.io/x?access_token="));
    assert!(!text_has_secret("a?access_token=z"));
}

#[test]
fn secret_flag_before_a_value_hits() {
    for flag in [
        "--token",
        "--api-key",
        "--apikey",
        "--password",
        "--secret",
        "--key",
        "--API-KEY",
    ] {
        assert!(args_have_secret(&["srv", flag, "abc"]), "{flag}");
    }
    assert!(args_have_secret(&["--token=abc"]));
}

#[test]
fn flags_without_a_value_or_other_flags_are_clean() {
    assert!(!args_have_secret(&["srv", "--token"]));
    assert!(!args_have_secret(&["--token="]));
    assert!(!args_have_secret(&["--keyboard", "x", "--verbose"]));
    assert!(!args_have_secret(&[]));
}

#[test]
fn comment_with_a_value_hit_or_a_secret_assignment_hits() {
    assert!(comment_has_secret("// \"api_key\": \"sk-abc\""));
    assert!(comment_has_secret("/* token: ghp_x */"));
    assert!(comment_has_secret("// \"password\": \"hunter2\""));
    assert!(comment_has_secret("// api_key = abc"));
}

#[test]
fn plain_comment_is_clean() {
    assert!(!comment_has_secret("// c"));
    assert!(!comment_has_secret("// TODO: add a password field"));
    assert!(!comment_has_secret("/* the theme: dark */"));
    assert!(!comment_has_secret("// see: key"));
}

#[test]
fn flags_named_like_secrets_hit_with_or_without_equals() {
    for args in [
        &["--github-token", "x"][..],
        &["--auth-token=x"],
        &["--AWS-SECRET-ACCESS-KEY", "x"],
        &["-e", "API_KEY=x"],
        &["PGPASSWORD=x"],
        &["--env=API_KEY=x"],
        &["--header", "Authorization: Bearer x"],
        &["-H", "Cookie: a=b"],
        &["--header=Authorization: Bearer x"],
    ] {
        assert!(args_have_secret(args), "{args:?}");
    }
}

#[test]
fn ordinary_args_stay_clean() {
    for args in [
        &["--theme", "dark"][..],
        &["-e", "PATH=/bin"],
        &["API_KEY="],
        &["--header", "Accept: application/json"],
        &["--header"],
        &["--header", "Name:", "x"],
        &["--header", "Authorization:  "],
        &["--auth-token"],
        &["password: string", "x"],
        &["--no-color", "a=b"],
        &["https://h.io/x?token=1"],
    ] {
        assert!(!args_have_secret(args), "{args:?}");
    }
}
