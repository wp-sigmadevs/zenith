use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

use tempfile::TempDir;

use super::*;
use crate::test_support::{all_kinds, make_fifo};

fn invalid() -> FsError {
    FsError(ErrorKind::InvalidInput)
}

/// `T`, the canonical config folder `C = T/config` and a `DiskPrivateFs` over it.
fn setup() -> (TempDir, PathBuf, crate::DiskPrivateFs) {
    let temp = TempDir::new().unwrap();
    fs::create_dir(temp.path().join("config")).unwrap();
    let root = config_root(&temp.path().join("config")).unwrap();
    let disk = crate::DiskPrivateFs::new(root.clone()).unwrap();
    (temp, root, disk)
}

fn put(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn text(value: &str) -> LocalFile {
    LocalFile::Text(Redacted::new(value.to_string()))
}

fn keys(found: &LocalFiles) -> Vec<&str> {
    found.files.keys().map(String::as_str).collect()
}

#[test]
fn reads_enabled_kinds_only() {
    let (_temp, root, disk) = setup();
    put(&root, "settings.json", r#"{"api_key":"sk-LOCAL"}"#);
    put(&root, "keymap.json", "[]");
    put(&root, "snippets/php.json", "{}");
    put(&root, "snippets/.DS_Store", "x");
    put(&root, "snippets/a b!.json", "{}");
    put(&root, "snippets/notes.txt", "x");
    put(&root, "themes/t.json", "{}");
    put(&root, "templates/x.php", "x");
    let settings = SyncSettings {
        keymap: false,
        themes: false,
        ..all_kinds()
    };
    let found = read_local(&disk, &root, &settings).unwrap();
    assert_eq!(keys(&found), ["settings.json", "snippets/php.json"]);
    assert_eq!(
        found.files["settings.json"],
        text(r#"{"api_key":"sk-LOCAL"}"#)
    );
    assert_eq!(found.files["snippets/php.json"], text("{}"));
    assert!(found.skipped_folders.is_empty());
    assert!(!format!("{found:?}").contains("sk-LOCAL"));
}

#[test]
fn nothing_there_is_empty() {
    let (_temp, root, disk) = setup();
    let found = read_local(&disk, &root, &all_kinds()).unwrap();
    assert!(found.files.is_empty());
    assert!(found.skipped_folders.is_empty());
}

#[test]
fn size_cap_is_exact() {
    let (_temp, root, disk) = setup();
    put(&root, "settings.json", &"a".repeat(MAX_FILE_BYTES));
    put(&root, "keymap.json", &"a".repeat(MAX_FILE_BYTES + 1));
    let found = read_local(&disk, &root, &all_kinds()).unwrap();
    assert_eq!(found.files["settings.json"], text(&"a".repeat(262_144)));
    assert_eq!(
        found.files["keymap.json"],
        LocalFile::Skipped(LocalSkip::TooLarge)
    );
}

#[test]
fn bad_text_is_skipped_not_absent() {
    let (_temp, root, disk) = setup();
    fs::create_dir(root.join("snippets")).unwrap();
    fs::write(root.join("snippets/a.json"), [0xff, 0xfe, b'{', b'}']).unwrap();
    put(&root, "snippets/b.json", "{}");
    let found = read_local(&disk, &root, &all_kinds()).unwrap();
    assert_eq!(
        found.files["snippets/a.json"],
        LocalFile::Skipped(LocalSkip::NotUtf8)
    );
    assert_eq!(found.files["snippets/b.json"], text("{}"));
}

#[test]
fn links_and_special_files_are_skipped() {
    let (temp, root, disk) = setup();
    let out = temp.path().join("outside.json");
    fs::write(&out, r#"{"x":1}"#).unwrap();
    symlink(&out, root.join("settings.json")).unwrap();
    put(&root, "snippets/real.json", "{}");
    symlink(
        root.join("snippets/real.json"),
        root.join("snippets/in.json"),
    )
    .unwrap();
    make_fifo(&root.join("snippets/f.json"));
    fs::create_dir(root.join("snippets/d.json")).unwrap();

    let found = read_local(&disk, &root, &all_kinds()).unwrap();
    let skipped = LocalFile::Skipped(LocalSkip::Unreadable(invalid()));
    for path in [
        "settings.json",
        "snippets/in.json",
        "snippets/f.json",
        "snippets/d.json",
    ] {
        assert_eq!(found.files.get(path), Some(&skipped), "{path}");
    }
    assert_eq!(found.files["snippets/real.json"], text("{}"));
    assert_eq!(fs::read_to_string(&out).unwrap(), r#"{"x":1}"#);
}

#[test]
fn linked_folder_is_skipped_whole() {
    let (temp, root, disk) = setup();
    let elsewhere = temp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("x.json"), "{}").unwrap();
    symlink(&elsewhere, root.join("snippets")).unwrap();
    put(&root, "themes/t.json", "{}");

    let found = read_local(&disk, &root, &all_kinds()).unwrap();
    assert_eq!(keys(&found), ["themes/t.json"]);
    assert_eq!(found.skipped_folders, [(FileKind::Snippet, invalid())]);
    assert_eq!(found.files["themes/t.json"], text("{}"));
}

#[test]
fn config_root_resolves_a_linked_folder() {
    let (temp, root, _disk) = setup();
    put(&root, "settings.json", r#"{"theme":"A"}"#);
    symlink(&root, temp.path().join("link")).unwrap();
    let out = temp.path().join("outside.json");
    fs::write(&out, r#"{"x":1}"#).unwrap();

    let linked = config_root(&temp.path().join("link")).unwrap();
    assert_eq!(linked, root);
    let disk = crate::DiskPrivateFs::new(linked.clone()).unwrap();
    let found = read_local(&disk, &linked, &all_kinds()).unwrap();
    assert_eq!(found.files["settings.json"], text(r#"{"theme":"A"}"#));
    assert_eq!(
        config_root(&temp.path().join("missing")),
        Err(FsError(ErrorKind::NotFound))
    );
    assert_eq!(config_root(&out), Err(invalid()));
}

#[test]
fn file_count_is_capped() {
    let (_temp, root, disk) = setup();
    put(&root, "settings.json", "{}");
    put(&root, "keymap.json", "[]");
    for n in 0..298 {
        put(&root, &format!("snippets/s{n}.json"), "{}");
    }
    let found = read_local(&disk, &root, &all_kinds()).unwrap();
    assert_eq!(found.files.len(), 300);
    put(&root, "snippets/one-more.json", "{}");
    assert_eq!(
        read_local(&disk, &root, &all_kinds()).unwrap_err(),
        LocalReadError::TooManyFiles
    );
}

#[test]
fn a_root_that_is_gone_is_an_error_not_an_empty_folder() {
    let (_temp, root, disk) = setup();
    put(&root, "settings.json", "{}");
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(
        read_local(&disk, &root, &all_kinds()),
        Err(LocalReadError::RootGone(FsError(ErrorKind::NotFound)))
    );
}

#[test]
fn case_clashes_cover_every_source() {
    let clashes = case_clashes([
        "settings.json",
        "snippets/PHP.json",
        "themes/a.json",
        "snippets/php.json",
        "snippets/php.json",
        "themes/A.json",
    ]);
    let expected: BTreeSet<String> = [
        "snippets/PHP.json",
        "snippets/php.json",
        "themes/A.json",
        "themes/a.json",
    ]
    .map(String::from)
    .into();
    assert_eq!(clashes, expected);
    assert!(case_clashes(["snippets/php.json", "snippets/php.json"]).is_empty());
}
