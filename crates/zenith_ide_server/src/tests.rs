use crate::{
    IdeServerSettings,
    lockfile::{LockContent, ide_dir_from, remove_lockfile, write_lockfile},
    token::{ct_eq, new_token},
};
use gpui::TestAppContext;
use settings::{Settings as _, SettingsStore};
use std::{ffi::OsStr, path::Path};

#[gpui::test]
fn settings_defaults(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        crate::init(cx);
        assert_eq!(
            IdeServerSettings::get_global(cx),
            &IdeServerSettings {
                enabled: false,
                port: 0,
                claude_code_lockfile: true
            }
        );
    });
}

#[test]
fn token_is_32_lower_hex_and_unique() {
    let (a, b) = (new_token(), new_token());
    for t in [&a, &b] {
        assert_eq!(t.len(), 32);
        assert!(t.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')), "{t}");
    }
    assert_ne!(a, b);
}

#[test]
fn ct_eq_cases() {
    assert!(ct_eq(b"abc", b"abc"));
    assert!(!ct_eq(b"abc", b"abd"));
    assert!(!ct_eq(b"abc", b"abcd"));
    assert!(ct_eq(b"", b""));
}

#[test]
fn ide_dir_from_env() {
    let home = Path::new("/h");
    assert_eq!(ide_dir_from(None, home), Path::new("/h/.claude/ide"));
    assert_eq!(
        ide_dir_from(Some(OsStr::new("")), home),
        Path::new("/h/.claude/ide")
    );
    assert_eq!(
        ide_dir_from(Some(OsStr::new("/cfg")), home),
        Path::new("/cfg/ide")
    );
}

fn content(token: &str) -> LockContent<'_> {
    LockContent {
        pid: std::process::id(),
        workspace_folders: vec!["/dir".to_string()],
        ide_name: "Zenith",
        transport: "ws",
        auth_token: token,
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn lockfile_is_0600_and_named_by_port() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        let path =
            write_lockfile(&dir, 51724, &content("0123456789abcdef0123456789abcdef")).unwrap();
        assert_eq!(path, dir.join("51724.lock"));
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(&dir), 0o700);
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["ideName"], "Zenith");
        assert_eq!(json["transport"], "ws");
        assert_eq!(json["pid"], std::process::id());
        assert_eq!(json["workspaceFolders"], serde_json::json!(["/dir"]));
        assert_eq!(json["authToken"], "0123456789abcdef0123456789abcdef");
        // Only the lock file is left: the temp file was renamed.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn lockfile_tightens_an_existing_loose_dir() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        write_lockfile(&dir, 1, &content("t")).unwrap();
        assert_eq!(mode(&dir), 0o700);
    }

    #[test]
    fn lockfile_replaces_a_previous_lock_for_the_same_port() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        write_lockfile(&dir, 2, &content("old")).unwrap();
        let path = write_lockfile(&dir, 2, &content("new")).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(json["authToken"], "new");
    }

    #[test]
    fn failed_write_leaves_no_temp_file() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        std::fs::create_dir_all(dir.join("9.lock")).unwrap();
        assert!(write_lockfile(&dir, 9, &content("t")).is_err());
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("9.lock")]);
    }

    #[test]
    fn lockfile_refuses_symlinked_dir() {
        let root = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        symlink(target.path(), &dir).unwrap();
        assert!(write_lockfile(&dir, 51724, &content("t")).is_err());
        assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
    }

    #[test]
    fn lockfile_refuses_symlinked_target() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        std::fs::create_dir(&dir).unwrap();
        let victim = root.path().join("victim");
        std::fs::write(&victim, "keep").unwrap();
        symlink(&victim, dir.join("7.lock")).unwrap();
        assert!(write_lockfile(&dir, 7, &content("t")).is_err());
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    }

    #[test]
    fn remove_lockfile_removes_a_regular_file() {
        let root = tempfile::tempdir().unwrap();
        let path = write_lockfile(&root.path().join("ide"), 3, &content("t")).unwrap();
        remove_lockfile(&path);
        assert!(!path.exists());
    }

    #[test]
    fn remove_lockfile_ignores_symlink() {
        let root = tempfile::tempdir().unwrap();
        let real = root.path().join("real");
        std::fs::write(&real, "keep").unwrap();
        let link = root.path().join("1.lock");
        symlink(&real, &link).unwrap();
        remove_lockfile(&link);
        assert!(real.exists());
        assert!(
            link.symlink_metadata().is_ok(),
            "the link itself is not ours to delete either"
        );
    }
}
