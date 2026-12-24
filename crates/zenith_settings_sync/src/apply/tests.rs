use std::{
    fs,
    os::unix::fs::{PermissionsExt as _, symlink},
    path::{Path, PathBuf},
};

use chrono::TimeZone as _;
use tempfile::TempDir;

use super::*;
use crate::DiskPrivateFs;

const OLD: &str = r#"{"theme":"A"}"#;
const NEW: &str = r#"{"theme":"B"}"#;
const EDIT: &str = r#"{"theme":"C"}"#;
const X: &str = r#"{"php":{}}"#;

struct Fixture {
    temp: TempDir,
    c: PathBuf,
    cfs: DiskPrivateFs,
    bk: PathBuf,
    sfs: DiskPrivateFs,
}

impl Fixture {
    fn new() -> Self {
        let temp = TempDir::new().unwrap();
        fs::create_dir(temp.path().join("config")).unwrap();
        fs::create_dir(temp.path().join("sync")).unwrap();
        let c = fs::canonicalize(temp.path().join("config")).unwrap();
        let s = fs::canonicalize(temp.path().join("sync")).unwrap();
        Self {
            cfs: DiskPrivateFs::new(c.clone()).unwrap(),
            sfs: DiskPrivateFs::new(s.clone()).unwrap(),
            bk: s.join("backups"),
            c,
            temp,
        }
    }

    fn put(&self, path: &str, text: &str) {
        let file = self.c.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.c.join(path)).unwrap()
    }

    fn run(&self) -> PathBuf {
        self.bk.join("20261216T100000Z")
    }

    fn apply(&self, changes: &[LocalChange<'_>]) -> Result<Applied, ApplyError> {
        apply_local(&self.cfs, &self.c, &self.sfs, &self.bk, now(), changes)
    }
}

/// The config file system, except that a write first asserts that `backup` already exists.
struct BackupFirst<'a> {
    inner: &'a DiskPrivateFs,
    backup: PathBuf,
}

impl PrivateFs for BackupFirst<'_> {
    fn create_dir_private(&self, path: &Path) -> Result<(), FsError> {
        self.inner.create_dir_private(path)
    }

    fn write_private(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        assert!(self.backup.exists(), "a file was written before its backup");
        self.inner.write_private(path, bytes)
    }

    fn list_dir(&self, path: &Path) -> Result<Vec<String>, FsError> {
        self.inner.list_dir(path)
    }

    fn remove_dir_all(&self, path: &Path) -> Result<(), FsError> {
        self.inner.remove_dir_all(path)
    }

    fn read_private(&self, path: &Path, max: usize) -> Result<Option<Vec<u8>>, FsError> {
        self.inner.read_private(path, max)
    }
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 10, 0, 0).unwrap()
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn red(text: &str) -> Redacted {
    Redacted::new(text.to_string())
}

fn strings(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

fn invalid() -> FsError {
    FsError(std::io::ErrorKind::InvalidInput)
}

#[test]
fn write_backs_up_first() {
    let f = Fixture::new();
    f.put("settings.json", OLD);
    fs::set_permissions(f.c.join("settings.json"), fs::Permissions::from_mode(0o644)).unwrap();
    let (old, new) = (red(OLD), red(NEW));
    let checked = BackupFirst {
        inner: &f.cfs,
        backup: f.run().join("settings.json"),
    };
    let applied = apply_local(
        &checked,
        &f.c,
        &f.sfs,
        &f.bk,
        now(),
        &[LocalChange {
            path: "settings.json",
            expected: Some(&old),
            op: LocalOp::Write(&new),
        }],
    )
    .unwrap();
    assert_eq!(applied.backup_dir, Some(f.run()));
    assert_eq!(applied.done, strings(&["settings.json"]));
    assert!(applied.changed.is_empty());
    let saved = f.run().join("settings.json");
    assert_eq!(fs::read_to_string(&saved).unwrap(), OLD);
    assert_eq!(mode(&saved), 0o600);
    assert_eq!(mode(&f.run()), 0o700);
    let written = f.c.join("settings.json");
    assert_eq!(f.read("settings.json"), NEW);
    assert!(fs::symlink_metadata(&written).unwrap().is_file());
    assert_eq!(mode(&written), 0o600);
    let names: Vec<_> = fs::read_dir(&f.c).unwrap().collect();
    assert_eq!(names.len(), 1, "a temp file was left behind");
}

#[test]
fn new_file_makes_its_folder_without_backup() {
    let f = Fixture::new();
    let text = red("{}");
    let applied = f
        .apply(&[LocalChange {
            path: "snippets/php.json",
            expected: None,
            op: LocalOp::Write(&text),
        }])
        .unwrap();
    assert_eq!(applied.backup_dir, None);
    assert!(!f.bk.exists());
    assert_eq!(f.read("snippets/php.json"), "{}");
    assert_eq!(mode(&f.c.join("snippets")), 0o700);
}

#[test]
fn changed_since_read_is_left_alone() {
    let f = Fixture::new();
    f.put("settings.json", EDIT);
    f.put("snippets/new.json", r#"{"n":1}"#);
    f.put("keymap.json", "[]");
    let (old, new, empty, list, braces) = (red(OLD), red(NEW), red("{}"), red("[]"), red("[{}]"));
    let applied = f
        .apply(&[
            LocalChange {
                path: "settings.json",
                expected: Some(&old),
                op: LocalOp::Write(&new),
            },
            LocalChange {
                path: "snippets/new.json",
                expected: None,
                op: LocalOp::Write(&empty),
            },
            LocalChange {
                path: "keymap.json",
                expected: Some(&list),
                op: LocalOp::Write(&braces),
            },
        ])
        .unwrap();
    assert_eq!(
        applied.changed,
        strings(&["settings.json", "snippets/new.json"])
    );
    assert_eq!(applied.done, strings(&["keymap.json"]));
    assert_eq!(f.read("settings.json"), EDIT);
    assert_eq!(f.read("snippets/new.json"), r#"{"n":1}"#);
    assert_eq!(f.read("keymap.json"), "[{}]");
    let backed_up: Vec<_> = fs::read_dir(f.run()).unwrap().collect();
    assert_eq!(backed_up.len(), 1);
    assert_eq!(
        fs::read_to_string(f.run().join("keymap.json")).unwrap(),
        "[]"
    );
}

#[test]
fn delete_and_conflict_share_one_run() {
    let f = Fixture::new();
    fs::create_dir_all(&f.bk).unwrap();
    // 19 old runs named like stamps, then the newest equal to NOW.
    let stamps: Vec<String> = (0..19)
        .map(|n| format!("20261215T{n:02}0000Z"))
        .chain(["20261216T100000Z".to_string()])
        .collect();
    for stamp in &stamps {
        fs::create_dir(f.bk.join(stamp)).unwrap();
    }
    f.put("snippets/php.json", X);
    f.put("keymap.json", "[]");
    let (x, list) = (red(X), red("[]"));
    let applied = f
        .apply(&[
            LocalChange {
                path: "snippets/php.json",
                expected: Some(&x),
                op: LocalOp::Delete,
            },
            LocalChange {
                path: "keymap.json",
                expected: Some(&list),
                op: LocalOp::BackupOnly,
            },
        ])
        .unwrap();
    let run = f.bk.join("20261216T100001Z");
    assert_eq!(applied.backup_dir, Some(run.clone()));
    assert_eq!(applied.done, strings(&["snippets/php.json", "keymap.json"]));
    assert_eq!(
        fs::read_to_string(run.join("snippets/php.json")).unwrap(),
        X
    );
    assert_eq!(fs::read_to_string(run.join("keymap.json")).unwrap(), "[]");
    assert!(!f.c.join("snippets/php.json").exists());
    assert!(f.c.join("snippets").is_dir());
    assert_eq!(f.read("keymap.json"), "[]");
    let left = fs::read_dir(&f.bk).unwrap().count();
    assert_eq!(left, 20);
    assert!(!f.bk.join(&stamps[0]).exists());
}

#[test]
fn never_through_a_link_or_out_of_bounds() {
    // (a) a linked file
    let f = Fixture::new();
    let out = f.temp.path().join("outside.json");
    fs::write(&out, r#"{"x":1}"#).unwrap();
    symlink(&out, f.c.join("settings.json")).unwrap();
    let (expected, new, empty) = (red(r#"{"x":1}"#), red(NEW), red("{}"));
    let applied = f
        .apply(&[LocalChange {
            path: "settings.json",
            expected: Some(&expected),
            op: LocalOp::Write(&new),
        }])
        .unwrap();
    assert_eq!(applied.changed, strings(&["settings.json"]));
    assert_eq!(fs::read_to_string(&out).unwrap(), r#"{"x":1}"#);
    assert!(
        fs::symlink_metadata(f.c.join("settings.json"))
            .unwrap()
            .is_symlink()
    );
    assert_eq!(applied.backup_dir, None);
    assert!(!f.bk.exists());

    // (b) a linked folder
    let f = Fixture::new();
    let elsewhere = f.temp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    symlink(&elsewhere, f.c.join("snippets")).unwrap();
    let applied = f
        .apply(&[LocalChange {
            path: "snippets/new.json",
            expected: None,
            op: LocalOp::Write(&empty),
        }])
        .unwrap();
    assert_eq!(applied.changed, strings(&["snippets/new.json"]));
    assert!(!elsewhere.join("new.json").exists());

    // (c) a path outside the allowlist stops the run before anything is touched
    let f = Fixture::new();
    f.put("settings.json", OLD);
    let old = red(OLD);
    let result = f.apply(&[
        LocalChange {
            path: "settings.json",
            expected: Some(&old),
            op: LocalOp::Write(&new),
        },
        LocalChange {
            path: "../outside.json",
            expected: None,
            op: LocalOp::Write(&empty),
        },
    ]);
    assert_eq!(result, Err(ApplyError::Path(PathError::NotAllowed)));
    assert_eq!(f.read("settings.json"), OLD);
    assert!(!f.bk.exists());

    // templates never sync: refused with the rest untouched
    let result = f.apply(&[
        LocalChange {
            path: "settings.json",
            expected: Some(&old),
            op: LocalOp::Write(&new),
        },
        LocalChange {
            path: "templates/x.php",
            expected: None,
            op: LocalOp::Write(&empty),
        },
    ]);
    assert_eq!(result, Err(ApplyError::Path(PathError::NotAllowed)));
    assert_eq!(f.read("settings.json"), OLD);
    assert!(!f.c.join("templates").exists());
    assert!(!f.bk.exists());
}

#[test]
fn backup_failure_writes_nothing() {
    let f = Fixture::new();
    let elsewhere = f.temp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    symlink(&elsewhere, &f.bk).unwrap();
    f.put("settings.json", OLD);
    f.put("snippets/php.json", X);
    let (old, new, x) = (red(OLD), red(NEW), red(X));
    let result = f.apply(&[
        LocalChange {
            path: "settings.json",
            expected: Some(&old),
            op: LocalOp::Write(&new),
        },
        LocalChange {
            path: "snippets/php.json",
            expected: Some(&x),
            op: LocalOp::Delete,
        },
    ]);
    assert_eq!(result, Err(ApplyError::Backup(BackupError::Fs(invalid()))));
    assert_eq!(f.read("settings.json"), OLD);
    assert_eq!(f.read("snippets/php.json"), X);
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
}

#[test]
fn write_error_stops_and_names_done() {
    // 0500 does not stop root.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let f = Fixture::new();
    f.put("settings.json", OLD);
    let snippets = f.c.join("snippets");
    fs::create_dir(&snippets).unwrap();
    fs::set_permissions(&snippets, fs::Permissions::from_mode(0o500)).unwrap();
    let (old, new, empty, list) = (red(OLD), red(NEW), red("{}"), red("[]"));
    let result = f.apply(&[
        LocalChange {
            path: "settings.json",
            expected: Some(&old),
            op: LocalOp::Write(&new),
        },
        LocalChange {
            path: "snippets/b.json",
            expected: None,
            op: LocalOp::Write(&empty),
        },
        LocalChange {
            path: "keymap.json",
            expected: None,
            op: LocalOp::Write(&list),
        },
    ]);
    let after = (
        f.read("settings.json"),
        f.c.join("keymap.json").exists(),
        mode(&snippets),
    );
    fs::set_permissions(&snippets, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        result,
        Err(ApplyError::Write {
            path: "snippets/b.json".to_string(),
            done: strings(&["settings.json"]),
            backup_dir: Some(f.run()),
            error: FsError(std::io::ErrorKind::PermissionDenied),
        })
    );
    assert_eq!(after, (NEW.to_string(), false, 0o500));
}
