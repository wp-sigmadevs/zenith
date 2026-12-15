use std::{
    fs,
    os::unix::fs::{PermissionsExt as _, symlink},
    path::{Path, PathBuf},
};

use tempfile::TempDir;

use super::*;
use crate::{SyncState, backup_files};

const STAMP: &str = "20261215T120405Z";

/// `T` (the temp dir), `R = T/settings_sync` (not created) and a `DiskPrivateFs` rooted at `R`.
fn setup() -> (TempDir, PathBuf, DiskPrivateFs) {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("settings_sync");
    let disk = DiskPrivateFs::new(root.clone()).unwrap();
    (temp, root, disk)
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn invalid() -> FsError {
    FsError(ErrorKind::InvalidInput)
}

fn is_empty_dir(path: &Path) -> bool {
    fs::read_dir(path).unwrap().next().is_none()
}

#[test]
fn create_dir_private_makes_every_new_directory_0700() {
    let (_temp, root, disk) = setup();
    let leaf = root.join("backups").join(STAMP).join("snippets");
    assert_eq!(disk.create_dir_private(&leaf), Ok(()));
    for dir in [
        root.clone(),
        root.join("backups"),
        root.join("backups").join(STAMP),
        leaf,
    ] {
        assert_eq!(mode(&dir), 0o700, "{dir:?}");
    }
}

#[test]
fn create_dir_private_tightens_an_existing_directory() {
    let (_temp, root, disk) = setup();
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(mode(&root), 0o755);
    assert_eq!(disk.create_dir_private(&root), Ok(()));
    assert_eq!(mode(&root), 0o700);
}

#[test]
fn write_private_writes_0600_and_leaves_no_temp_file() {
    let (_temp, root, disk) = setup();
    disk.create_dir_private(&root).unwrap();
    let target = root.join("state.json");
    assert_eq!(disk.write_private(&target, b"{}"), Ok(()));
    assert_eq!(fs::read(&target).unwrap(), b"{}");
    assert_eq!(mode(&target), 0o600);
    assert_eq!(disk.list_dir(&root), Ok(vec!["state.json".to_string()]));
}

#[test]
fn write_private_replaces_a_looser_file_with_a_0600_one() {
    let (_temp, root, disk) = setup();
    disk.create_dir_private(&root).unwrap();
    let target = root.join("state.json");
    fs::write(&target, b"old").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(disk.write_private(&target, b"new"), Ok(()));
    assert_eq!(fs::read(&target).unwrap(), b"new");
    assert_eq!(mode(&target), 0o600);
}

#[test]
fn write_private_refuses_a_symlinked_target() {
    let (temp, root, disk) = setup();
    disk.create_dir_private(&root).unwrap();
    let out = temp.path().join("out.json");
    fs::write(&out, b"keep").unwrap();
    let target = root.join("state.json");
    symlink(&out, &target).unwrap();
    assert_eq!(disk.write_private(&target, b"new"), Err(invalid()));
    assert_eq!(fs::read(&out).unwrap(), b"keep");
    assert!(fs::symlink_metadata(&target).unwrap().is_symlink());
}

#[test]
fn write_private_refuses_a_dangling_symlinked_target() {
    let (temp, root, disk) = setup();
    disk.create_dir_private(&root).unwrap();
    let missing = temp.path().join("missing");
    symlink(&missing, root.join("state.json")).unwrap();
    assert_eq!(
        disk.write_private(&root.join("state.json"), b"new"),
        Err(invalid())
    );
    assert!(!missing.exists());
}

#[test]
fn a_symlinked_root_is_refused() {
    let (temp, root, disk) = setup();
    let elsewhere = temp.path().join("else");
    fs::create_dir(&elsewhere).unwrap();
    symlink(&elsewhere, &root).unwrap();
    assert_eq!(
        disk.create_dir_private(&root.join("backups")),
        Err(invalid())
    );
    assert_eq!(
        disk.write_private(&root.join("state.json"), b"x"),
        Err(invalid())
    );
    assert!(is_empty_dir(&elsewhere));
}

#[test]
fn a_symlinked_directory_below_the_root_is_refused() {
    let (temp, root, disk) = setup();
    disk.create_dir_private(&root).unwrap();
    let elsewhere = temp.path().join("else");
    fs::create_dir(&elsewhere).unwrap();
    symlink(&elsewhere, root.join("backups")).unwrap();
    assert_eq!(
        disk.create_dir_private(&root.join("backups").join(STAMP)),
        Err(invalid())
    );
    assert_eq!(
        disk.write_private(&root.join("backups").join("x.json"), b"x"),
        Err(invalid())
    );
    assert!(is_empty_dir(&elsewhere));
}

#[test]
fn a_path_outside_the_root_or_with_dot_dot_is_refused() {
    let (temp, root, disk) = setup();
    disk.create_dir_private(&root).unwrap();
    let outside = temp.path().join("other.json");
    assert_eq!(disk.write_private(&outside, b"x"), Err(invalid()));
    let dotted = root.join("backups").join("..").join("..").join("x.json");
    assert_eq!(disk.write_private(&dotted, b"x"), Err(invalid()));
    assert!(!outside.exists());
    assert!(!temp.path().join("x.json").exists());
    assert!(!root.join("x.json").exists());
}

#[test]
fn a_relative_root_is_refused() {
    assert_eq!(
        DiskPrivateFs::new("settings_sync".into()).map(|_| ()),
        Err(invalid())
    );
    assert_eq!(
        DiskPrivateFs::new("/a/../settings_sync".into()).map(|_| ()),
        Err(invalid())
    );
}

#[test]
fn remove_dir_all_does_not_follow_a_symlink_inside() {
    let (temp, root, disk) = setup();
    let run = root.join("backups").join(STAMP);
    disk.create_dir_private(&run).unwrap();
    let outside = temp.path().join("od");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("f"), b"f").unwrap();
    symlink(&outside, run.join("l")).unwrap();
    assert_eq!(disk.remove_dir_all(&run), Ok(()));
    assert!(!run.exists());
    assert!(outside.join("f").exists());
}

#[test]
fn remove_dir_all_on_a_symlink_removes_only_the_link() {
    let (temp, root, disk) = setup();
    let backups = root.join("backups");
    disk.create_dir_private(&backups).unwrap();
    let outside = temp.path().join("od");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("f"), b"f").unwrap();
    let link = backups.join(STAMP);
    symlink(&outside, &link).unwrap();
    assert_eq!(disk.remove_dir_all(&link), Ok(()));
    assert!(fs::symlink_metadata(&link).is_err());
    assert!(outside.join("f").exists());
}

#[test]
fn remove_dir_all_of_a_missing_directory_is_ok_and_the_root_is_refused() {
    let (_temp, root, disk) = setup();
    disk.create_dir_private(&root).unwrap();
    assert_eq!(disk.remove_dir_all(&root.join("nope")), Ok(()));
    assert_eq!(disk.remove_dir_all(&root), Err(invalid()));
    assert!(root.exists());
}

#[test]
fn list_dir_is_sorted_and_refuses_a_symlinked_directory() {
    let (temp, root, disk) = setup();
    let backups = root.join("backups");
    disk.create_dir_private(&backups.join("x")).unwrap();
    disk.create_dir_private(&backups.join(STAMP)).unwrap();
    assert_eq!(
        disk.list_dir(&backups),
        Ok(vec![STAMP.to_string(), "x".to_string()])
    );
    let elsewhere = temp.path().join("else");
    fs::create_dir(&elsewhere).unwrap();
    symlink(&elsewhere, root.join("linked")).unwrap();
    assert_eq!(disk.list_dir(&root.join("linked")), Err(invalid()));
}

#[test]
fn read_private_reads_at_most_max_plus_one_and_refuses_non_files() {
    use std::os::unix::net::UnixListener;

    let (temp, root, disk) = setup();
    disk.create_dir_private(&root).unwrap();
    let file = root.join("a.json");
    assert_eq!(disk.read_private(&file, 10), Ok(None));
    fs::write(&file, b"abc").unwrap();
    assert_eq!(disk.read_private(&file, 10), Ok(Some(b"abc".to_vec())));
    fs::write(&file, [b'x'; 11]).unwrap();
    assert_eq!(disk.read_private(&file, 10), Ok(Some(vec![b'x'; 11])));
    fs::write(&file, [b'x'; 50]).unwrap();
    assert_eq!(disk.read_private(&file, 10), Ok(Some(vec![b'x'; 11])));

    let out = temp.path().join("out.json");
    fs::write(&out, b"secret").unwrap();
    symlink(&out, root.join("link.json")).unwrap();
    assert_eq!(
        disk.read_private(&root.join("link.json"), 10),
        Err(invalid())
    );

    let _socket = UnixListener::bind(root.join("sock")).unwrap();
    assert_eq!(disk.read_private(&root.join("sock"), 10), Err(invalid()));

    fs::create_dir(root.join("dir")).unwrap();
    assert_eq!(disk.read_private(&root.join("dir"), 10), Err(invalid()));
}

/// A FIFO at `path`. `mkfifo` has no safe std API, so a test-only child process makes it.
#[allow(clippy::disallowed_methods)]
fn make_fifo(path: &Path) {
    let made = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .unwrap();
    assert!(made.success());
}

#[test]
fn read_private_does_not_block_on_a_fifo() {
    use std::os::unix::fs::OpenOptionsExt as _;
    use std::time::Duration;

    let (_temp, root, disk) = setup();
    disk.create_dir_private(&root).unwrap();
    let fifo = root.join("pipe");
    make_fifo(&fifo);

    let (sender, receiver) = std::sync::mpsc::channel();
    let reader = {
        let fifo = fifo.clone();
        std::thread::spawn(move || sender.send(disk.read_private(&fifo, 10)).ok())
    };
    let result = receiver.recv_timeout(Duration::from_secs(5));
    if result.is_err() {
        // Open the write end (O_RDWR|O_NONBLOCK never blocks) so the stuck reader can finish.
        // No join: with both guards gone the reader may read a FIFO that never reaches EOF, and
        // a join would hang instead of failing. The reader thread is left behind.
        let _unblock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&fifo)
            .unwrap();
        drop(reader);
        panic!("read_private blocked on a FIFO");
    }
    assert_eq!(result, Ok(Err(invalid())));
}

#[test]
fn read_private_with_a_huge_max_does_not_overflow() {
    let (_temp, root, disk) = setup();
    disk.create_dir_private(&root).unwrap();
    fs::write(root.join("a.json"), b"abc").unwrap();
    assert_eq!(
        disk.read_private(&root.join("a.json"), usize::MAX),
        Ok(Some(b"abc".to_vec()))
    );
}

#[test]
fn remove_dir_all_unlinks_a_stray_file_or_fifo_and_never_opens_it() {
    let (_temp, root, disk) = setup();
    let backups = root.join("backups");
    disk.create_dir_private(&backups).unwrap();
    let file = backups.join(STAMP);
    fs::write(&file, b"stray").unwrap();
    assert_eq!(disk.remove_dir_all(&file), Ok(()));
    assert!(fs::symlink_metadata(&file).is_err());
    let fifo = backups.join("20261215T120406Z");
    make_fifo(&fifo);
    assert_eq!(disk.remove_dir_all(&fifo), Ok(()));
    assert!(fs::symlink_metadata(&fifo).is_err());
}

#[test]
fn a_stray_stamp_named_file_does_not_stop_the_prune() {
    let (_temp, root, disk) = setup();
    let backups = root.join("backups");
    for n in 0..crate::KEEP_RUNS {
        let stamp = format!("20261215T1204{n:02}Z");
        backup_files(&disk, &backups, &stamp, &[("keymap.json", b"k")]).unwrap();
    }
    fs::write(backups.join("20000101T000000Z"), b"stray").unwrap();
    backup_files(
        &disk,
        &backups,
        "20261215T130000Z",
        &[("keymap.json", b"k")],
    )
    .unwrap();
    let names = disk.list_dir(&backups).unwrap();
    assert!(!names.contains(&"20000101T000000Z".to_string()));
    assert!(names.contains(&"20261215T130000Z".to_string()));
    assert_eq!(names.len(), crate::KEEP_RUNS);
}

#[test]
fn remove_dir_all_under_a_missing_parent_is_ok_but_a_symlinked_parent_is_refused() {
    let (temp, root, disk) = setup();
    let leaf = root.join("backups").join(STAMP);
    assert_eq!(disk.remove_dir_all(&leaf), Ok(()));
    disk.create_dir_private(&root).unwrap();
    assert_eq!(disk.remove_dir_all(&leaf), Ok(()));
    let elsewhere = temp.path().join("else");
    fs::create_dir_all(elsewhere.join(STAMP)).unwrap();
    symlink(&elsewhere, root.join("backups")).unwrap();
    assert_eq!(disk.remove_dir_all(&leaf), Err(invalid()));
    assert!(elsewhere.join(STAMP).exists());
}

#[test]
fn read_private_with_no_root_yet_is_none_but_a_symlinked_root_is_refused() {
    let (temp, root, disk) = setup();
    assert_eq!(disk.read_private(&root.join("state.json"), 10), Ok(None));
    let elsewhere = temp.path().join("else");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("state.json"), b"{}").unwrap();
    symlink(&elsewhere, &root).unwrap();
    assert_eq!(
        disk.read_private(&root.join("state.json"), 10),
        Err(invalid())
    );
}

#[test]
fn backup_files_on_disk_uses_private_modes_everywhere() {
    let (_temp, root, disk) = setup();
    let backups = root.join("backups");
    let run = backup_files(
        &disk,
        &backups,
        STAMP,
        &[("keymap.json", b"k"), ("snippets/php.json", b"{}")],
    )
    .unwrap();
    assert_eq!(fs::read(run.join("keymap.json")).unwrap(), b"k");
    assert_eq!(fs::read(run.join("snippets/php.json")).unwrap(), b"{}");
    assert_eq!(mode(&run.join("keymap.json")), 0o600);
    assert_eq!(mode(&run.join("snippets/php.json")), 0o600);
    for dir in [&root, &backups, &run, &run.join("snippets")] {
        assert_eq!(mode(dir), 0o700, "{dir:?}");
    }
}

#[test]
fn state_saves_and_loads_on_disk() {
    let (_temp, root, disk) = setup();
    let state = SyncState {
        generation_seen: 7,
        ..SyncState::default()
    };
    assert_eq!(SyncState::load(&disk, &root), Ok(None));
    state.save(&disk, &root).unwrap();
    assert_eq!(SyncState::load(&disk, &root), Ok(Some(state)));
    assert_eq!(mode(&root.join("state.json")), 0o600);
}
