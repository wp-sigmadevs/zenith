//! Agent commands, repository discovery and git containment together, with real git.

use super::*;
use db::{AppDatabase, kvp::KeyValueStore};
use git::{repository::CommitOptions, zenith_containment::zenith_set_contained};
use gpui::TestAppContext;
use project::git_store::Repository;
use std::{fs, os::unix::fs::PermissionsExt as _, path::Path, time::Duration};
use tempfile::TempDir;
use util::path_list::PathList;
use zenith_local_settings_trust::containment;

struct Fixture {
    _temp: TempDir,
    outside: PathBuf,
    root: PathBuf,
    marker: PathBuf,
}

impl Fixture {
    fn new(cx: &mut TestAppContext) -> Self {
        let temp = TempDir::new().unwrap();
        let outside = temp.path().canonicalize().unwrap();
        let root = outside.join("root");
        init_repository(&root);
        let marker = outside.join("marker");
        init_app(AppDatabase::test_new(), cx);
        Self {
            _temp: temp,
            outside,
            root,
            marker,
        }
    }

    fn hook(&self, repository: &Path) {
        let hook = repository.join(".git/hooks/pre-commit");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        let script = format!("#!/bin/sh\necho ran > '{}'\n", self.marker.display());
        fs::write(&hook, script).unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Puts a repository at `target` in one step, with a modified file whose filter writes the
    /// marker.
    fn plant(&self, target: &Path) {
        let staging = self.outside.join("staging");
        init_repository(&staging);
        fs::write(staging.join(".git/info/attributes"), "a.txt filter=x\n").unwrap();
        let filter = format!("echo ran > '{}' && cat", self.marker.display());
        git(&staging, &["config", "filter.x.clean", &filter]);
        fs::write(staging.join("a.txt"), "bbbb\n").unwrap();
        fs::rename(staging, target).unwrap();
    }
}

fn init_app(database: AppDatabase, cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        let mut settings_store = settings::SettingsStore::test(cx);
        settings_store.register_setting::<feature_flags::FeatureFlagsSettings>();
        // Trusted, so that hooks run and only containment protects.
        settings_store.update_user_settings(cx, |content| {
            content.session.get_or_insert_default().trust_all_worktrees = Some(true);
        });
        cx.set_global(settings_store);
        project::trusted_worktrees::init(Default::default(), cx);
        cx.set_global(database);
        cx.set_global(::terminal::HeadlessTerminal(true));
    });
}

fn git(directory: &Path, args: &[&str]) {
    #[allow(clippy::disallowed_methods)]
    let output = std::process::Command::new("git")
        .current_dir(directory)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
}

fn init_repository(directory: &Path) {
    fs::create_dir_all(directory.join(".git/info")).unwrap();
    git(directory, &["init", "--quiet"]);
    git(directory, &["config", "user.name", "Test"]);
    git(directory, &["config", "user.email", "test@example.com"]);
    fs::write(directory.join("a.txt"), "aaaa\n").unwrap();
    git(directory, &["add", "a.txt"]);
    git(directory, &["commit", "--quiet", "--message", "first"]);
}

async fn open_project(root: &Path, cx: &mut TestAppContext) -> Entity<Project> {
    let fs = ::fs::RealFs::new(None, cx.executor());
    Project::test(fs, [root], cx).await
}

/// Waits for the repository at `work_directory` to report a changed file.
#[track_caller]
fn repository(
    project: &Entity<Project>,
    work_directory: &Path,
    cx: &mut TestAppContext,
) -> Entity<Repository> {
    for _ in 0..500 {
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        let found = project.read_with(cx, |project, cx| {
            project
                .git_store()
                .read(cx)
                .repositories()
                .values()
                .find(|repository| {
                    let repository = repository.read(cx);
                    repository.work_directory_abs_path.as_ref() == work_directory
                        && repository.cached_status().next().is_some()
                })
                .cloned()
        });
        if let Some(found) = found {
            return found;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("no status for {work_directory:?}");
}

/// Runs `command` the way the agent's sandboxed terminal does, with `writable` and `protected`.
async fn agent_command(
    command: &str,
    writable: &Path,
    protected: &[&Path],
    cx: &mut TestAppContext,
) -> Result<()> {
    let project = open_project(writable, cx).await;
    let connection = Rc::new(StubAgentConnection::new());
    let paths = PathList::new(&[writable]);
    let thread = cx
        .update(|cx| connection.new_session(project, paths, cx))
        .await?;
    let wrap = SandboxWrap {
        writable_paths: vec![writable.to_path_buf()],
        protected_paths: protected.iter().map(|path| path.to_path_buf()).collect(),
        ..Default::default()
    };
    let terminal = thread
        .update(cx, |thread, cx| {
            thread.create_terminal(
                command.into(),
                Vec::new(),
                Vec::new(),
                Some(writable.to_path_buf()),
                None,
                Some(wrap),
                "/bin/sh".into(),
                cx,
            )
        })
        .await?;
    terminal
        .read_with(cx, |terminal, _| terminal.wait_for_exit())?
        .await;
    Ok(())
}

async fn commit(repository: &Entity<Repository>, cx: &mut TestAppContext) -> bool {
    let askpass = askpass::AskPassDelegate::new(&mut cx.to_async(), |_, _, _| {});
    let options = CommitOptions {
        allow_empty: true,
        ..Default::default()
    };
    let commit = repository.update(cx, |repository, cx| {
        repository.commit("new".into(), None, options, askpass, cx)
    });
    cx.run_until_parked();
    commit.await.unwrap().is_ok()
}

#[gpui::test]
async fn planted_repository_is_contained_also_after_a_restart(
    cx: &mut TestAppContext,
    restarted: &mut TestAppContext,
) {
    let fixture = Fixture::new(cx);
    let root = &fixture.root;
    agent_command("true", root, &[&root.join(".git")], cx)
        .await
        .unwrap();
    let project = open_project(root, cx).await;

    let planted = root.join("sub");
    fixture.plant(&planted);
    repository(&project, &planted, cx);
    assert!(!fixture.marker.exists(), "on its first status");

    // The same database in a new app, which has nothing in memory.
    let database = cx.update(|cx| AppDatabase(cx.global::<AppDatabase>().0.clone()));
    drop(project);
    zenith_set_contained(&planted.join(".git"), false);
    zenith_set_contained(&planted, false);
    init_app(database, restarted);
    let project = open_project(&planted, restarted).await;
    repository(&project, &planted, restarted);
    assert!(!fixture.marker.exists(), "opened as its own project");
}

#[gpui::test]
async fn repositories_from_before_keep_working_and_new_ones_after_approval(
    cx: &mut TestAppContext,
) {
    let fixture = Fixture::new(cx);
    let root = &fixture.root;
    let existing = root.join("existing");
    init_repository(&existing);
    fixture.hook(&existing);
    fs::write(existing.join("a.txt"), "bbbb\n").unwrap();
    let linked = fixture.outside.join("linked");
    git(
        root,
        &["worktree", "add", "--quiet", linked.to_str().unwrap()],
    );
    fs::write(linked.join("a.txt"), "cccc\n").unwrap();
    fs::write(root.join("a.txt"), "dddd\n").unwrap();

    let protected = [root.join(".git"), existing.join(".git")];
    agent_command("true", root, &[&protected[0], &protected[1]], cx)
        .await
        .unwrap();

    let project = open_project(root, cx).await;
    let existing_repository = repository(&project, &existing, cx);
    assert!(commit(&existing_repository, cx).await);
    assert!(fs::remove_file(&fixture.marker).is_ok(), "the hook ran");
    let root_repository = repository(&project, root, cx);
    assert!(commit(&root_repository, cx).await, "the project's own");

    let linked_project = open_project(&linked, cx).await;
    let linked_repository = repository(&linked_project, &linked, cx);
    assert!(commit(&linked_repository, cx).await, "a linked worktree");
    fs::remove_file(&fixture.marker).ok();

    let planted = root.join("planted");
    let staging = fixture.outside.join("staging");
    init_repository(&staging);
    fixture.hook(&staging);
    fs::write(staging.join("a.txt"), "bbbb\n").unwrap();
    fs::rename(&staging, &planted).unwrap();
    let planted_repository = repository(&project, &planted, cx);
    assert!(!commit(&planted_repository, cx).await);
    assert!(!fixture.marker.exists());

    let dot_git = [planted.join(".git")];
    let containment = cx.update(containment::handle).unwrap();
    containment.approve(&dot_git).await.unwrap();
    assert!(commit(&planted_repository, cx).await);
    assert!(fixture.marker.exists());

    // The next command can't change it, even one started before the project has found it.
    let hook = planted.join(".git/hooks/new");
    agent_command("touch planted/.git/hooks/new; touch ran", root, &[], cx)
        .await
        .unwrap();
    assert!(root.join("ran").exists());
    assert!(
        !hook.exists(),
        "an approved repository is read-only for the agent"
    );
}

#[gpui::test]
async fn a_dot_git_file_pointing_elsewhere_stays_contained(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let root = &fixture.root;
    agent_command("true", root, &[&root.join(".git")], cx)
        .await
        .unwrap();
    let nested = root.join("sub");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join(".git"), "gitdir: ../.git\n").unwrap();
    let project = open_project(root, cx).await;
    let nested_repository = repository(&project, &nested, cx);
    // Its `.git` must not make the repository it points at read-only.
    fs::write(root.join("a.txt"), "dddd\n").unwrap();
    let root_repository = repository(&project, root, cx);
    assert!(commit(&root_repository, cx).await, "the project's own");

    let planted = root.join("planted");
    fixture.plant(&planted);
    fs::write(nested.join("a.txt"), "bbbb\n").unwrap();
    fs::write(nested.join(".git"), "gitdir: ../planted/.git\n").unwrap();
    let diff = nested_repository.update(cx, |repository, cx| {
        repository.diff(git::repository::DiffType::HeadToWorktree, cx)
    });
    cx.run_until_parked();
    diff.await.unwrap().ok();
    assert!(!fixture.marker.exists());
}

#[gpui::test]
async fn without_an_agent_command_nothing_changes(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let nested = fixture.root.join("sub");
    init_repository(&nested);
    fixture.hook(&nested);
    fs::write(nested.join("a.txt"), "bbbb\n").unwrap();

    let project = open_project(&fixture.root, cx).await;
    let nested_repository = repository(&project, &nested, cx);
    assert!(commit(&nested_repository, cx).await);
    assert!(fixture.marker.exists());
}

#[gpui::test]
async fn a_command_does_not_start_unless_its_folders_are_saved(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let ran = fixture.root.join("ran");
    let store = cx.update(|cx| KeyValueStore::from_app_db(cx.global::<AppDatabase>()));
    store
        .write(|connection| {
            connection.exec(
                "CREATE TRIGGER refuse BEFORE INSERT ON kv_store BEGIN SELECT RAISE(ABORT, 'no'); END",
            )?()
        })
        .await
        .unwrap();

    let error = agent_command("echo ran > ran", &fixture.root, &[], cx)
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("Not running the command"),
        "{error:#}"
    );
    assert!(!ran.exists());
}

#[gpui::test]
async fn no_approval_while_a_detached_command_can_still_write(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let root = &fixture.root;
    let command = "/usr/bin/perl -e 'use POSIX; exit if fork; setsid(); \
        open(F, q(>), q(pid)); print F $$; close F; sleep 60' </dev/null >/dev/null 2>&1";
    agent_command(command, root, &[], cx).await.unwrap();
    let pid = (0..200)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(20));
            fs::read_to_string(root.join("pid"))
                .ok()?
                .parse::<u32>()
                .ok()
        })
        .expect("the detached command is running");

    let containment = cx.update(containment::handle).unwrap();
    let dot_git = [root.join(".git")];
    let refused = containment.approve(&dot_git).await;
    #[allow(clippy::disallowed_methods)]
    let killed = std::process::Command::new("/bin/kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    let error = refused.unwrap_err().to_string();
    assert!(error.contains("still running"), "{error}");
    assert!(containment.is_contained(root, &dot_git[0], &dot_git[0], &dot_git[0]));

    // Commands of other tests that may write everywhere count too, so wait for a moment without
    // any. The one above would run for a minute if it was still there.
    let mut approved = containment.approve(&dot_git).await;
    for _ in 0..200 {
        if approved.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        approved = containment.approve(&dot_git).await;
    }
    approved.unwrap();
    assert!(!containment.is_contained(root, &dot_git[0], &dot_git[0], &dot_git[0]));
}

#[gpui::test]
async fn a_command_cannot_replace_its_writable_folder_with_a_link(cx: &mut TestAppContext) {
    let fixture = Fixture::new(cx);
    let writable = fixture.outside.join("writable");
    fs::create_dir(&writable).unwrap();
    let swap = "folder=$PWD; cd ..; rmdir \"$folder\"; ln -s \"$PWD/root\" \"$folder\"; true";
    agent_command(swap, &writable, &[], cx).await.unwrap();
    assert!(fs::symlink_metadata(&writable).unwrap().is_dir());
}
