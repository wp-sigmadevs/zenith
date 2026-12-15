use std::{cell::RefCell, collections::BTreeMap};

use super::*;

/// In-memory `PrivateFs` that records the mode each node was created with.
#[derive(Default)]
pub(crate) struct MemFs {
    /// `Some(bytes)` for a file, `None` for a directory.
    pub nodes: RefCell<BTreeMap<PathBuf, (Option<Vec<u8>>, u32)>>,
}

impl MemFs {
    pub fn file(&self, path: &str) -> Option<(Vec<u8>, u32)> {
        match self.nodes.borrow().get(Path::new(path)) {
            Some((Some(bytes), mode)) => Some((bytes.clone(), *mode)),
            _ => None,
        }
    }

    pub fn dir_mode(&self, path: &str) -> Option<u32> {
        match self.nodes.borrow().get(Path::new(path)) {
            Some((None, mode)) => Some(*mode),
            _ => None,
        }
    }
}

impl PrivateFs for MemFs {
    fn create_dir_private(&self, path: &Path) -> Result<(), FsError> {
        let mut nodes = self.nodes.borrow_mut();
        for dir in path.ancestors().filter(|p| *p != Path::new("/")) {
            nodes.entry(dir.to_path_buf()).or_insert((None, 0o700));
        }
        Ok(())
    }

    fn write_private(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        self.nodes
            .borrow_mut()
            .insert(path.to_path_buf(), (Some(bytes.to_vec()), 0o600));
        Ok(())
    }

    fn list_dir(&self, path: &Path) -> Result<Vec<String>, FsError> {
        Ok(self
            .nodes
            .borrow()
            .keys()
            .filter(|p| p.parent() == Some(path))
            .filter_map(|p| p.file_name()?.to_str().map(str::to_string))
            .collect())
    }

    fn remove_dir_all(&self, path: &Path) -> Result<(), FsError> {
        self.nodes.borrow_mut().retain(|p, _| !p.starts_with(path));
        Ok(())
    }

    fn read_private(&self, path: &Path, max: usize) -> Result<Option<Vec<u8>>, FsError> {
        Ok(self
            .file(path.to_str().unwrap_or_default())
            .map(|(bytes, _)| {
                let end = bytes.len().min(max.saturating_add(1));
                bytes[..end].to_vec()
            }))
    }
}

const ROOT: &str = "/data/settings_sync/backups";

fn stamp(n: usize) -> String {
    format!("20261205T12{:02}{:02}Z", n / 60, n % 60)
}

#[test]
fn a_backup_run_holds_the_old_bytes_with_private_modes() {
    let fs = MemFs::default();
    let run = backup_files(
        &fs,
        Path::new(ROOT),
        "20261205T120000Z",
        &[("keymap.json", b"old keymap"), ("snippets/php.json", b"{}")],
    )
    .unwrap();
    assert_eq!(run, Path::new(ROOT).join("20261205T120000Z"));
    let file = format!("{ROOT}/20261205T120000Z/keymap.json");
    assert_eq!(fs.file(&file), Some((b"old keymap".to_vec(), 0o600)));
    for dir in [
        ROOT.to_string(),
        format!("{ROOT}/20261205T120000Z"),
        format!("{ROOT}/20261205T120000Z/snippets"),
    ] {
        assert_eq!(fs.dir_mode(&dir), Some(0o700), "{dir}");
    }
    assert!(
        fs.file(&format!("{ROOT}/20261205T120000Z/snippets/php.json"))
            .is_some()
    );
}

#[test]
fn twenty_one_runs_keep_the_newest_twenty() {
    let fs = MemFs::default();
    for n in 0..21 {
        backup_files(&fs, Path::new(ROOT), &stamp(n), &[("keymap.json", b"x")]).unwrap();
    }
    let mut names = fs.list_dir(Path::new(ROOT)).unwrap();
    names.sort();
    assert_eq!(names.len(), KEEP_RUNS);
    assert_eq!(names.first(), Some(&stamp(1)));
    assert_eq!(names.last(), Some(&stamp(20)));
    assert!(
        fs.file(&format!("{ROOT}/{}/keymap.json", stamp(0)))
            .is_none()
    );
}

#[test]
fn pruning_never_touches_entries_that_are_not_stamps() {
    let fs = MemFs::default();
    fs.write_private(&Path::new(ROOT).join("0notes.txt"), b"mine")
        .unwrap();
    fs.create_dir_private(&Path::new(ROOT).join("0keep-me"))
        .unwrap();
    for n in 0..25 {
        backup_files(&fs, Path::new(ROOT), &stamp(n), &[]).unwrap();
    }
    assert!(fs.file(&format!("{ROOT}/0notes.txt")).is_some());
    assert_eq!(fs.dir_mode(&format!("{ROOT}/0keep-me")), Some(0o700));
}

#[test]
fn a_bad_stamp_a_bad_path_or_a_reused_stamp_is_refused_before_any_write() {
    let fs = MemFs::default();
    for stamp in [
        "",
        "../x",
        "20261205T120000",
        "2026-12-05T12:00:00Z",
        "20261205T120000Z/x",
    ] {
        let err = backup_files(&fs, Path::new(ROOT), stamp, &[]).unwrap_err();
        assert_eq!(err, BackupError::BadStamp, "{stamp}");
    }
    for path in [
        "../x",
        "/etc/passwd",
        "tasks.json",
        "snippets/../settings.json",
    ] {
        let err = backup_files(&fs, Path::new(ROOT), "20261205T120000Z", &[(path, b"x")]);
        assert!(matches!(err, Err(BackupError::Path(_))), "{path}");
    }
    assert!(fs.nodes.borrow().is_empty());
    backup_files(
        &fs,
        Path::new(ROOT),
        "20261205T120000Z",
        &[("keymap.json", b"first")],
    )
    .unwrap();
    let again = backup_files(
        &fs,
        Path::new(ROOT),
        "20261205T120000Z",
        &[("keymap.json", b"second")],
    );
    assert_eq!(again, Err(BackupError::StampInUse));
    let kept = fs.file(&format!("{ROOT}/20261205T120000Z/keymap.json"));
    assert_eq!(kept.map(|(bytes, _)| bytes), Some(b"first".to_vec()));
}

fn at(seconds: i64, nanos: u32) -> DateTime<Utc> {
    DateTime::from_timestamp(seconds, nanos).unwrap()
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| name.to_string()).collect()
}

#[test]
fn next_stamp_names_now_when_nothing_exists() {
    assert_eq!(
        next_stamp(at(1_797_336_245, 0), &[]),
        Some("20261215T120405Z".to_string())
    );
}

#[test]
fn next_stamp_moves_one_second_past_the_newest_stamp() {
    let now = at(1_797_336_245, 0);
    let cases: [(&[&str], Option<&str>); 8] = [
        (&["20261215T120405Z"], Some("20261215T120406Z")),
        (&["20261215T235959Z"], Some("20261216T000000Z")),
        (&["20261231T235959Z"], Some("20270101T000000Z")),
        (&["99991231T235959Z"], None),
        (&["20261399T999999Z", "notes.txt"], Some("20261215T120405Z")),
        (&["20261399T120000Z"], Some("20261215T120405Z")),
        (&["20261216T250000Z"], Some("20261215T120405Z")),
        (&["20261201T000000Z"], Some("20261215T120405Z")),
    ];
    for (existing, want) in cases {
        assert_eq!(
            next_stamp(now, &names(existing)),
            want.map(str::to_string),
            "{existing:?}"
        );
    }
}

#[test]
fn next_stamp_cuts_seconds_instead_of_rounding() {
    assert_eq!(
        next_stamp(at(1_797_336_245, 999_000_000), &[]),
        Some("20261215T120405Z".to_string())
    );
}
