use super::*;

#[test]
fn licence_key_is_secret_r5() {
    assert!(is_secret_name("licenceKey"));
    assert!(is_secret_name("license_key"));
    assert!(is_secret_name("LicenceKey"));
}

#[test]
fn common_secret_names_are_flagged() {
    for name in [
        "api_key",
        "apiKey",
        "X-Api-Key",
        "PGPASSWORD",
        "access_token",
        "client_secret",
        "Authorization",
        "new_password1",
        "user%5Bpassword%5D",
    ] {
        assert!(is_secret_name(name), "{name}");
    }
}

#[test]
fn ordinary_names_are_not_flagged() {
    for name in [
        "theme",
        "command",
        "total_tokens",
        "secretary",
        "tab_size",
        "next_token",
        "api_url",
        "",
    ] {
        assert!(!is_secret_name(name), "{name}");
    }
}

#[test]
fn segments_split_on_separators_and_humps() {
    assert_eq!(name_segments("php_binary"), ["php", "binary"]);
    assert_eq!(name_segments("apiUrl"), ["api", "url"]);
    assert_eq!(name_segments("X-Api-Key2"), ["x", "api", "key"]);
}
