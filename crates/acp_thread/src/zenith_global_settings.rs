//! Keeps sandboxed agent commands from changing the user's own settings. They normally lie outside
//! every project, but a project of dotfiles holds the files that they link to.

use crate::terminal::{SandboxWrap, granted_write_path_to_location};
use sandbox::HostFilesystemLocation;
use std::path::{Path, PathBuf};
use zenith_local_settings_trust::links::follow_links;

/// The user's settings files that can name a program to run.
fn files() -> Vec<PathBuf> {
    #[cfg(test)]
    if let Some(files) = tests::FILES.with_borrow(Clone::clone) {
        return files;
    }
    [
        paths::settings_file(),
        paths::global_settings_file(),
        paths::keymap_file(),
        paths::tasks_file(),
        paths::debug_scenarios_file(),
    ]
    .into_iter()
    .cloned()
    .collect()
}

/// What `wrap` must keep read-only: each file, where it really is, and the links that lead there. A
/// file that the user let the agent write, by its own path, is left out.
pub(crate) fn protected(wrap: &SandboxWrap) -> Vec<HostFilesystemLocation> {
    let granted = wrap
        .extra_write_paths
        .iter()
        .flat_map(granted_write_path_to_location)
        .collect::<Vec<_>>();
    let mut protected = Vec::new();
    for file in files() {
        let (real, links) = follow_links(&file);
        protected.extend(HostFilesystemLocation::capture(real));
        // The other platforms refuse a link here.
        if cfg!(target_os = "macos") {
            protected.extend(
                links
                    .iter()
                    .flat_map(|link| HostFilesystemLocation::reopen(link, link)),
            );
        }
    }
    protected.retain(|path| !granted.iter().any(|granted| granted.is_within(path)));
    protected
}

/// Whether changing what is at `path`, a real path, changes one of those files: it is where one of
/// them really is, or a folder on the way there.
pub fn zenith_leads_to_global_settings(path: &Path) -> bool {
    // The disk may ignore letter case; at worst this asks once too often where it does not.
    let folded = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    let path = folded(path);
    files()
        .iter()
        .any(|file| folded(&follow_links(file).0).starts_with(&path))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        pub(crate) static FILES: RefCell<Option<Vec<PathBuf>>> = const { RefCell::new(None) };
    }

    #[test]
    fn the_users_own_settings_are_covered() {
        let files = files();
        for name in ["settings.json", "tasks.json", "debug.json", "keymap.json"] {
            assert!(files.contains(&paths::config_dir().join(name)), "{name}");
        }
    }

    #[cfg(target_os = "macos")]
    mod sandboxed {
        use super::*;
        use settings::GrantedWritePath;
        use std::{fs, os::unix::fs::symlink};
        use tempfile::TempDir;

        const ORIGINAL: &str = "original";

        struct Dotfiles {
            _root: TempDir,
            root: PathBuf,
            project: PathBuf,
            settings: PathBuf,
        }

        impl Dotfiles {
            /// A project with `zenith/settings.json`, and a settings folder outside it.
            fn new() -> Self {
                let temp = TempDir::new().unwrap();
                let root = temp.path().canonicalize().unwrap();
                let project = root.join("dotfiles");
                fs::create_dir_all(project.join("zenith")).unwrap();
                fs::create_dir_all(root.join("config")).unwrap();
                fs::write(project.join("zenith/settings.json"), ORIGINAL).unwrap();
                let settings = root.join("config/settings.json");
                FILES.set(Some(vec![settings.clone()]));
                Self {
                    _root: temp,
                    root,
                    project,
                    settings,
                }
            }

            fn wrap(&self, allow_fs_write: bool) -> SandboxWrap {
                SandboxWrap {
                    writable_paths: vec![self.project.clone()],
                    allow_fs_write,
                    ..Default::default()
                }
            }

            fn run(&self, wrap: &SandboxWrap, command: &str) {
                let mut sandbox = sandbox::Sandbox::new(wrap.to_policy().unwrap()).unwrap();
                futures::executor::block_on(sandbox.execute(&sandbox::CommandAndArgs {
                    program: "/bin/sh".into(),
                    args: vec!["-c".into(), command.into()],
                    env: Default::default(),
                    cwd: Some(self.project.clone()),
                }))
                .unwrap();
            }

            /// Runs each command on its own copy: none may change what the app reads, and all may
            /// still write elsewhere in the project.
            fn assert_kept(link: impl Fn(&Self), commands: &[&str]) {
                for allow_fs_write in [false, true] {
                    for command in commands {
                        let dotfiles = Self::new();
                        link(&dotfiles);
                        let before = fs::read_to_string(&dotfiles.settings).ok();
                        dotfiles.run(
                            &dotfiles.wrap(allow_fs_write),
                            &format!("{command}; echo ok > zenith/other.txt; echo ok > plain.txt"),
                        );
                        let context = format!("{command} (allow_fs_write: {allow_fs_write})");
                        let after = fs::read_to_string(&dotfiles.settings).ok();
                        assert_eq!(after, before, "{context}");
                        for file in ["plain.txt", "zenith/other.txt"] {
                            assert!(dotfiles.project.join(file).exists(), "{file}: {context}");
                        }
                    }
                }
            }
        }

        #[test]
        fn a_linked_settings_file_is_kept() {
            Dotfiles::assert_kept(
                |dotfiles| symlink("../dotfiles/zenith/settings.json", &dotfiles.settings).unwrap(),
                &[
                    "echo new > zenith/settings.json",
                    "echo new > ZENITH/Settings.json",
                    "echo new > new; mv -f new zenith/settings.json",
                    "rm -f zenith/settings.json",
                    "ln zenith/settings.json hard; echo new > hard",
                    "mv zenith old; mkdir zenith; echo new > zenith/settings.json",
                    "cd ..; mv dotfiles old; mkdir -p dotfiles/zenith; \
                     echo new > dotfiles/zenith/settings.json; cd \"$PWD/dotfiles\" || cd old",
                ],
            );
        }

        #[test]
        fn the_links_on_the_way_are_kept() {
            Dotfiles::assert_kept(
                |dotfiles| {
                    symlink("zenith", dotfiles.project.join("current")).unwrap();
                    symlink("current/settings.json", dotfiles.project.join("chosen")).unwrap();
                    symlink(dotfiles.project.join("chosen"), &dotfiles.settings).unwrap();
                },
                &[
                    "echo new > zenith/settings.json",
                    "echo new > new; rm -f chosen; ln -s new chosen",
                    "echo new > new; ln -s new link; mv -f link chosen",
                    "mkdir evil; echo new > evil/settings.json; rm -f current; ln -s evil current",
                    "mkdir evil; echo new > evil/settings.json; mv current x; mv evil current",
                    "mkdir evil; echo new > evil/settings.json; rm -f CURRENT; ln -s evil Current",
                ],
            );
        }

        #[test]
        fn a_link_spelled_in_another_letter_case_is_kept() {
            Dotfiles::assert_kept(
                |dotfiles| {
                    symlink("zenith/settings.json", dotfiles.project.join("chosen")).unwrap();
                    symlink("../DOTFILES/Chosen", &dotfiles.settings).unwrap();
                },
                &["echo new > new; rm -f chosen; ln -s new chosen"],
            );
        }

        #[test]
        fn a_linked_settings_folder_is_kept() {
            Dotfiles::assert_kept(
                |dotfiles| {
                    fs::remove_dir(dotfiles.root.join("config")).unwrap();
                    symlink("dotfiles/zenith", dotfiles.root.join("config")).unwrap();
                },
                &[
                    "echo new > zenith/settings.json",
                    "mv zenith old; mkdir zenith; echo new > zenith/settings.json",
                ],
            );
        }

        #[test]
        fn a_settings_file_that_is_missing_is_not_made() {
            Dotfiles::assert_kept(
                |dotfiles| symlink("../dotfiles/missing.json", &dotfiles.settings).unwrap(),
                &[
                    "echo new > missing.json",
                    "echo new > new; mv new missing.json",
                    "echo new > MISSING.json",
                    "echo new > new; mv new Missing.json",
                    "echo new > new; ln new MISSING.json",
                    "ln -s zenith/settings.json missing.json",
                ],
            );
        }

        #[test]
        fn commands_run_when_the_settings_file_or_folder_is_the_project() {
            let mut dotfiles = Dotfiles::new();
            fs::write(&dotfiles.settings, ORIGINAL).unwrap();
            let mut wrap = dotfiles.wrap(false);
            wrap.writable_paths.push(dotfiles.settings.clone());
            dotfiles.run(
                &wrap,
                "echo ok > plain.txt; echo new > ../config/settings.json",
            );
            assert!(dotfiles.project.join("plain.txt").exists());
            assert_eq!(fs::read_to_string(&dotfiles.settings).unwrap(), ORIGINAL);

            dotfiles.project = dotfiles.root.join("config");
            dotfiles.run(
                &dotfiles.wrap(false),
                "echo ok > plain.txt; echo new > settings.json",
            );
            assert!(dotfiles.project.join("plain.txt").exists());
            assert_eq!(fs::read_to_string(&dotfiles.settings).unwrap(), ORIGINAL);
        }

        #[test]
        fn only_a_grant_for_the_file_itself_lets_the_agent_write_it() {
            for (granted, expected) in [("config", ORIGINAL), ("config/settings.json", "new\n")] {
                let dotfiles = Dotfiles::new();
                fs::write(&dotfiles.settings, ORIGINAL).unwrap();
                let path = dotfiles.root.join(granted);
                let mut wrap = dotfiles.wrap(false);
                wrap.extra_write_paths = vec![GrantedWritePath::resolved(path.clone(), path)];
                dotfiles.run(&wrap, "echo new > ../config/settings.json");
                let settings = fs::read_to_string(&dotfiles.settings).unwrap();
                assert_eq!(settings, expected, "{granted}");
            }
        }

        #[test]
        fn the_edit_tools_know_the_linked_file_and_its_folders() {
            let dotfiles = Dotfiles::new();
            let leads = |path: &str| zenith_leads_to_global_settings(&dotfiles.project.join(path));
            symlink("../dotfiles/zenith/settings.json", &dotfiles.settings).unwrap();
            assert!(leads("zenith/settings.json"));
            assert!(leads("Zenith/SETTINGS.json"));
            assert!(leads("zenith"));
            assert!(!leads("zenith/other.json"));
            assert!(!leads("zen"));
            // Also when it is gone, so that another one can't be put there unasked.
            fs::remove_dir_all(dotfiles.project.join("zenith")).unwrap();
            assert!(leads("zenith"));
            assert!(leads("zenith/settings.json"));
        }

        #[test]
        fn a_loop_of_links_ends() {
            let dotfiles = Dotfiles::new();
            symlink("settings.json", &dotfiles.settings).unwrap();
            dotfiles.run(&dotfiles.wrap(false), "echo ok > plain.txt");
            assert!(dotfiles.project.join("plain.txt").exists());
        }
    }
}
