use super::*;

#[test]
fn allowed_paths_and_their_kinds() {
    assert_eq!(check_path("settings.json"), Ok(FileKind::Settings));
    assert_eq!(check_path("keymap.json"), Ok(FileKind::Keymap));
    assert_eq!(check_path("snippets/php.json"), Ok(FileKind::Snippet));
    assert_eq!(check_path("themes/a b.json"), Ok(FileKind::Theme));
    assert_eq!(
        check_path("templates/PHP Class.php"),
        Ok(FileKind::Template)
    );
    assert_eq!(check_path("templates/a-b_c.1"), Ok(FileKind::Template));
}

#[test]
fn name_length_is_exactly_96() {
    let name = |n: usize| format!("templates/{}", "a".repeat(n));
    assert_eq!(check_path(&name(96)), Ok(FileKind::Template));
    assert_eq!(check_path(&name(97)), Err(PathError::NotAllowed));
    let json = |n: usize| format!("snippets/{}.json", "a".repeat(n));
    assert_eq!(check_path(&json(91)), Ok(FileKind::Snippet));
    assert_eq!(check_path(&json(92)), Err(PathError::NotAllowed));
}

#[test]
fn everything_else_is_refused() {
    for path in [
        "",
        "../x",
        "/etc/passwd",
        "snippets/../settings.json",
        "snippets\\a.json",
        "snippets/a\\b.json",
        "tasks.json",
        "debug.json",
        "development_credentials",
        "snippets/a/b.json",
        "templates/a/b",
        "snippets/",
        "snippets",
        "themes/.json",
        "themes/ .json",
        "snippets/a.JSON",
        "snippets/a.txt",
        "snippets/a.json/",
        "templates/..",
        "templates/.",
        "templates/.hidden",
        "templates/ a",
        "templates/a ",
        "templates/a\0b",
        "templates/a\nb",
        "templates/é",
        "Settings.json",
        "./settings.json",
        "settings.json/",
        "other/a.json",
        "templates//a",
    ] {
        assert_eq!(check_path(path), Err(PathError::NotAllowed), "{path:?}");
    }
}

#[test]
fn extension_ids() {
    assert_eq!(check_extension_id("php"), Ok(()));
    assert_eq!(check_extension_id("blade-2"), Ok(()));
    assert_eq!(check_extension_id("a_b"), Ok(()));
    assert_eq!(check_extension_id(&"a".repeat(64)), Ok(()));
    for id in ["PHP", "../x", "", "a b", "a.b", "é"] {
        assert_eq!(
            check_extension_id(id),
            Err(PathError::BadExtensionId),
            "{id:?}"
        );
    }
    assert_eq!(
        check_extension_id(&"a".repeat(65)),
        Err(PathError::BadExtensionId)
    );
}

#[test]
fn extension_list_is_capped_and_every_id_checked() {
    let ok: Vec<String> = (0..200).map(|n| format!("e{n}")).collect();
    assert_eq!(check_extension_ids(&ok), Ok(()));
    let many: Vec<String> = (0..201).map(|n| format!("e{n}")).collect();
    assert_eq!(
        check_extension_ids(&many),
        Err(PathError::TooManyExtensions)
    );
    assert_eq!(
        check_extension_ids(&["php", "../x"]),
        Err(PathError::BadExtensionId)
    );
}

#[test]
fn resolved_parent_must_stay_under_the_config_dir() {
    let config = Path::new("/home/u/.config/zenith");
    for ok in ["/home/u/.config/zenith", "/home/u/.config/zenith/snippets"] {
        assert_eq!(ensure_within(config, Path::new(ok)), Ok(()), "{ok}");
    }
    for bad in [
        "/home/u/other",
        "/home/u/.config/zenith-evil",
        "/home/u/.config",
        "/home/u/.config/zenith/../../evil",
        "/home/u/.config/zenith/snippets/..",
        "snippets",
        "",
    ] {
        assert_eq!(
            ensure_within(config, Path::new(bad)),
            Err(PathError::OutsideConfigDir),
            "{bad}"
        );
    }
}
