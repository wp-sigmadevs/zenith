//! Git that the app runs in a "contained" repository (one something untrusted can write to) runs
//! read-only and without network, whatever that repository's config says. Separate from trust.

use crate::repository::GitBinary;
use anyhow::Context as _;
use collections::HashMap;
use parking_lot::RwLock;
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    path::{Path, PathBuf},
};
use util::command::{Command, new_command};

static CONTAINED: RwLock<BTreeSet<PathBuf>> = RwLock::new(BTreeSet::new());

/// Marks or unmarks a git directory, or a work folder: git is contained if either is marked.
/// Only macOS can contain git.
pub fn zenith_set_contained(directory: &Path, contained: bool) {
    // Only as spelled: what a link leads to can be a repository that isn't contained.
    let mut directories = CONTAINED.write();
    if contained {
        directories.insert(directory.to_path_buf());
    } else {
        directories.remove(directory);
    }
}

fn resolved(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Whether the app runs git read-only for this repository. Reads the disk.
pub fn is_contained(git_directory: &Path, working_directory: &Path) -> bool {
    if !cfg!(target_os = "macos") || CONTAINED.read().is_empty() {
        return false;
    }
    let paths = [git_directory, working_directory];
    let resolved = paths.map(resolved);
    let directories = CONTAINED.read();
    paths.iter().any(|path| directories.contains(*path))
        || resolved.iter().any(|path| directories.contains(path))
}

/// The command that runs git for this repository, ready for git's own arguments.
#[allow(clippy::disallowed_methods)]
#[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
pub(crate) fn zenith_git_command(
    git_binary_path: &Path,
    git_directory: &Path,
    working_directory: &Path,
) -> Command {
    #[cfg(target_os = "macos")]
    if is_contained(git_directory, working_directory) {
        let search_path = std::env::var_os("PATH").unwrap_or_default();
        return sandboxed_command(
            sandbox::zenith_read_only_profile(),
            absolute_program(git_binary_path, &search_path, working_directory),
        );
    }
    // The project's own `PATH` can put a folder of the project first.
    #[cfg(target_os = "macos")]
    if git_binary_path.is_absolute()
        && absolute_program(git_binary_path, OsStr::new(""), working_directory).is_none()
    {
        // A full path again: a bare name would be looked up in the same `PATH`.
        let search_path = std::env::var_os("PATH").unwrap_or_default();
        let git = absolute_program(Path::new("git"), &search_path, working_directory);
        return new_command(git.unwrap_or_else(|| "/usr/bin/git".into()));
    }
    new_command(git_binary_path)
}

/// Git for background work that only reads, in any project folder: always read-only and without
/// network on macOS, so what the repository's config names can do nothing.
#[allow(clippy::disallowed_methods)]
pub fn zenith_read_only_git(directory: &Path) -> Command {
    #[cfg(target_os = "macos")]
    let mut command = {
        let search_path = std::env::var_os("PATH").unwrap_or_default();
        sandboxed_command(
            sandbox::zenith_read_only_profile(),
            absolute_program(Path::new("git"), &search_path, directory),
        )
    };
    #[cfg(not(target_os = "macos"))]
    let mut command = new_command("git");
    command.current_dir(directory);
    command.args([
        "-c",
        "core.fsmonitor=false",
        "-c",
        "log.showSignature=false",
    ]);
    command.args(["--no-optional-locks", "--no-pager"]);
    command
}

/// Extra arguments that go directly after the subcommand, ahead of any `--`.
pub(crate) fn zenith_git_flags(
    subcommand: &OsStr,
    git_directory: &Path,
    working_directory: &Path,
) -> &'static [&'static str] {
    // These run git inside a submodule, to fetch or to see whether it is dirty, and that run obeys
    // the submodule's own config. `checkout` does so for its summary only.
    match subcommand.to_str() {
        Some("status") => &["--ignore-submodules=dirty"],
        Some("diff") if is_contained(git_directory, working_directory) => &[
            "--ignore-submodules=dirty",
            "--submodule=short",
            "--no-textconv",
        ],
        Some("diff") => &["--ignore-submodules=dirty", "--submodule=short"],
        Some("fetch" | "pull") => &["--no-recurse-submodules"],
        Some("checkout" | "switch") => &["--quiet"],
        _ => &[],
    }
}

/// Submodule paths in the index, which the agent can't write. `stash` and `add --all` run git inside
/// a submodule whatever its settings say, unless a pathspec leaves it out.
pub(crate) async fn zenith_submodules(git: &GitBinary) -> anyhow::Result<Vec<String>> {
    let output = git
        .build_command(&["ls-files", "--stage", "-z"])
        .output()
        .await?;
    anyhow::ensure!(
        output.status.success(),
        "Failed to list submodules:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|entry| entry.starts_with("160000 "))
        .filter_map(|entry| Some(entry.split_once('\t')?.1.to_string()))
        .collect())
}

pub(crate) fn zenith_exclude(submodules: &[String]) -> impl Iterator<Item = String> {
    submodules
        .iter()
        .map(|path| format!(":(top,exclude,literal){path}"))
}

/// `env` with settings that keep git out of submodules when it stashes by itself, as every pull that
/// merges does. They win over `.gitmodules`; `diff.ignoreSubmodules` alone doesn't.
// ponytail: a `.gitmodules` that changes while the pull runs isn't covered. Fetching and merging in
// two steps would make that time shorter.
pub(crate) async fn zenith_ignore_submodules(
    git: &GitBinary,
    env: &HashMap<String, String>,
) -> anyhow::Result<HashMap<String, String>> {
    let mut keys = vec!["diff.ignoreSubmodules".to_string()];
    // Git uses the first of these that exists.
    for source in [
        ["--file", ".gitmodules"],
        ["--blob", ":.gitmodules"],
        ["--blob", "HEAD:.gitmodules"],
    ] {
        let mut args = vec!["config", "--list", "-z", "--name-only"];
        args.extend(source);
        // It fails when there is no such file.
        let output = git.build_command(&args).output().await?;
        let names = String::from_utf8(output.stdout)
            .context("The project's .gitmodules has a name that is not valid UTF-8")?;
        keys.extend(names.split('\0').filter_map(|key| {
            let name = key.strip_prefix("submodule.")?.strip_suffix(".path")?;
            Some(format!("submodule.{name}.ignore"))
        }));
    }
    let mut env = env.clone();
    let first = zenith_config_count(&env);
    env.insert("GIT_CONFIG_COUNT".into(), (first + keys.len()).to_string());
    for (index, key) in keys.into_iter().enumerate() {
        let index = first + index;
        env.insert(format!("GIT_CONFIG_KEY_{index}"), key);
        env.insert(format!("GIT_CONFIG_VALUE_{index}"), "dirty".into());
    }
    Ok(env)
}

/// How many `GIT_CONFIG_KEY_n` settings a command with `env` already has: add the next after them.
pub(crate) fn zenith_config_count(env: &HashMap<String, String>) -> usize {
    let count = env.get("GIT_CONFIG_COUNT").cloned();
    count
        .or_else(|| std::env::var("GIT_CONFIG_COUNT").ok())
        .and_then(|count| count.parse().ok())
        .unwrap_or(0)
}

/// `git add --all`, without running git inside submodules.
pub(crate) async fn zenith_add_all(git: &GitBinary) -> anyhow::Result<()> {
    let submodules = zenith_submodules(git).await?;
    let mut args = vec!["add".to_string(), "--all".into(), "--".into(), ".".into()];
    args.extend(zenith_exclude(&submodules));
    git.run(&args).await?;
    if !submodules.is_empty() {
        // This only reads which commit a submodule is on.
        let mut args = vec![
            "update-index".to_string(),
            "--add".into(),
            "--remove".into(),
        ];
        args.push("--".into());
        args.extend(submodules);
        git.run(&args).await?;
    }
    Ok(())
}

/// With nothing to commit, `git commit` runs a status that enters submodules, so don't start it.
/// The same goes for amending so that the commit would become empty, compared with `HEAD^`.
/// A merge may be empty: then `merge` exists.
pub(crate) async fn zenith_ensure_staged(
    git: &GitBinary,
    parent: &str,
    merge: &str,
) -> anyhow::Result<()> {
    let unchanged = git
        .build_command(&["diff", "--cached", "--quiet", parent, "--"])
        .output()
        .await?
        .status
        .success();
    let merging = git
        .build_command(&["rev-parse", "--quiet", "--verify", merge])
        .output()
        .await?
        .status
        .success();
    anyhow::ensure!(
        !unchanged || merging,
        "nothing to commit, no changes are staged"
    );
    Ok(())
}

/// Fails closed: without a profile or a known git, the command cannot start.
#[cfg(target_os = "macos")]
#[allow(clippy::disallowed_methods)]
fn sandboxed_command(profile: anyhow::Result<String>, git: Option<PathBuf>) -> Command {
    let (Ok(profile), Some(git)) = (profile, git) else {
        log::error!("cannot sandbox git, not running it");
        // Nothing can exist below `/dev/null`, so spawning this always fails.
        return new_command("/dev/null/git-not-sandboxed");
    };
    let mut command = new_command("/usr/bin/sandbox-exec");
    command.arg("-p").arg(profile).arg(git);
    // Without the app's terminal: the sandbox lets a program type into the one it was started from.
    command.new_session(true);
    // LFS can't write its cache here, and a required filter would then fail every status.
    command.args(["-c", "filter.lfs.required=false"]);
    command
}

/// `sandbox-exec` would look a bare name up from the repository, so it gets a full path: never one
/// from a relative `PATH` entry or from inside the working directory.
#[cfg(target_os = "macos")]
fn absolute_program(
    program: &Path,
    search_path: &OsStr,
    working_directory: &Path,
) -> Option<PathBuf> {
    let working_directory = resolved(working_directory);
    let is_outside = |program: &PathBuf| {
        program.is_file()
            && !program.starts_with(&working_directory)
            && !resolved(program).starts_with(&working_directory)
    };
    if program.is_absolute() {
        return Some(program.to_path_buf()).filter(is_outside);
    }
    if program.components().count() != 1 {
        return None;
    }
    std::env::split_paths(search_path)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(program))
        .find(is_outside)
}

#[cfg(all(test, target_os = "macos"))]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use crate::repository::{CommitOptions, GitRepository as _, RealGitRepository};
    use gpui::TestAppContext;
    use std::{fs, net::TcpListener, process::Output, sync::Arc, sync::atomic::AtomicBool};
    use tempfile::TempDir;

    /// A repository with one committed file, and a place outside it where a planted program
    /// leaves a marker.
    struct Fixture {
        root: TempDir,
        repository: PathBuf,
        marker: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let root = TempDir::new().unwrap();
            let repository = root.path().join("repository");
            let marker = root.path().join("marker");
            init(&repository);
            Self {
                root,
                repository,
                marker,
            }
        }

        /// A program that writes the marker and then passes its input through.
        fn planted(&self) -> String {
            format!("echo ran > '{}' && cat", self.marker.display())
        }

        fn planted_hook(&self, name: &str) {
            use std::os::unix::fs::PermissionsExt as _;
            let hook = self.repository.join(".git/hooks").join(name);
            fs::create_dir_all(hook.parent().unwrap()).unwrap();
            fs::write(
                &hook,
                format!("#!/bin/sh\necho ran > '{}'\n", self.marker.display()),
            )
            .unwrap();
            fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        }

        fn take_marker(&self) -> bool {
            fs::remove_file(&self.marker).is_ok()
        }

        fn contain(&self) {
            zenith_set_contained(&self.repository.join(".git"), true);
        }
    }

    fn init(repository: &Path) {
        fs::create_dir_all(repository).unwrap();
        plain_git(repository, &["init", "--quiet"]);
        plain_git(repository, &["config", "user.name", "Test"]);
        plain_git(repository, &["config", "user.email", "test@example.com"]);
        fs::write(repository.join("a.txt"), "aaaa\n").unwrap();
        commit_all(repository);
    }

    fn commit_all(repository: &Path) {
        plain_git(repository, &["add", "--all"]);
        plain_git(
            repository,
            &["commit", "--quiet", "--allow-empty", "--message", "commit"],
        );
    }

    fn plain_git(directory: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .current_dir(directory)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Runs git the way the app does, in a trusted repository, so only containment protects.
    async fn app_git(repository: &Path, args: &[&str], cx: &mut TestAppContext) -> Output {
        cx.executor().allow_parking();
        let git = GitBinary::new(
            PathBuf::from("git"),
            repository.to_path_buf(),
            repository.join(".git"),
            cx.executor(),
            true,
        );
        git.build_command(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .await
            .unwrap()
    }

    #[track_caller]
    fn succeeded(output: Output) -> String {
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    #[gpui::test]
    async fn contained_status_runs_no_filter(cx: &mut TestAppContext) {
        for (driver, kind, attributes) in [
            ("x", "clean", ".gitattributes"),
            ("x", "process", ".gitattributes"),
            ("x", "clean", ".git/info/attributes"),
            ("lfs", "clean", ".gitattributes"),
        ] {
            let fixture = Fixture::new();
            let repository = &fixture.repository;
            fs::create_dir_all(repository.join(".git/info")).unwrap();
            fs::write(
                repository.join(attributes),
                format!("a.txt filter={driver}\n"),
            )
            .unwrap();
            commit_all(repository);
            let key = format!("filter.{driver}.{kind}");
            let program = if kind == "process" {
                // Git dies if a filter process exits mid-handshake, so this one answers it,
                // offering no capability, even when it can't write the marker.
                format!(
                    "echo ran > '{}'; printf '0016git-filter-server\\n000eversion=2\\n00000000'; cat > /dev/null",
                    fixture.marker.display()
                )
            } else {
                fixture.planted()
            };
            plain_git(repository, &["config", &key, &program]);
            if driver == "lfs" {
                plain_git(repository, &["config", "filter.lfs.required", "true"]);
            }
            fs::write(repository.join("a.txt"), "bbbb\n").unwrap();
            fixture.contain();

            let status = succeeded(app_git(repository, &["status", "--porcelain=v1"], cx).await);
            assert_eq!(status, " M a.txt\n", "{key} from {attributes}");
            assert!(!fixture.take_marker(), "{key} from {attributes}");
        }
    }

    #[gpui::test]
    async fn an_unattended_fetch_runs_no_hook(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let fixture = Fixture::new();
        let repository = &fixture.repository;
        let origin = fixture.root.path().join("origin");
        init(&origin);
        let url = origin.to_str().unwrap();
        plain_git(repository, &["remote", "add", "origin", url]);
        let real = RealGitRepository::new(
            &repository.join(".git"),
            None,
            Some("git".into()),
            cx.executor(),
        )
        .unwrap();
        real.set_trusted(true);
        for attended in [false, true] {
            fixture.planted_hook("reference-transaction");
            commit_all(&origin);
            let askpass =
                attended.then(|| askpass::AskPassDelegate::new(&mut cx.to_async(), |_, _, _| {}));
            real.fetch(
                crate::repository::FetchOptions::All,
                askpass,
                Arc::default(),
                cx.to_async(),
            )
            .await
            .unwrap();
            assert_eq!(fixture.take_marker(), attended);
        }
    }

    #[gpui::test]
    async fn contained_diff_and_blame_run_no_textconv(cx: &mut TestAppContext) {
        let fixture = Fixture::new();
        let repository = &fixture.repository;
        fs::write(repository.join(".gitattributes"), "a.txt diff=x\n").unwrap();
        commit_all(repository);
        plain_git(
            repository,
            &["config", "diff.x.textconv", &fixture.planted()],
        );
        fs::write(repository.join("a.txt"), "bbbb\n").unwrap();
        fixture.contain();

        let diff = succeeded(app_git(repository, &["diff"], cx).await);
        assert!(diff.contains("-aaaa\n+bbbb\n"), "{diff}");
        assert!(!fixture.take_marker());

        app_git(repository, &["blame", "--", "a.txt"], cx).await;
        assert!(!fixture.take_marker());
    }

    #[gpui::test]
    async fn contained_staging_fails_and_runs_no_hook(cx: &mut TestAppContext) {
        let fixture = Fixture::new();
        let repository = &fixture.repository;
        fixture.planted_hook("post-index-change");
        fs::write(repository.join("a.txt"), "bbbb\n").unwrap();
        let index = fs::read(repository.join(".git/index")).unwrap();
        fixture.contain();

        let args = ["update-index", "--add", "--remove", "--", "a.txt"];
        let output = app_git(repository, &args, cx).await;
        assert!(!output.status.success(), "{output:?}");
        assert!(!fixture.take_marker());
        assert_eq!(fs::read(repository.join(".git/index")).unwrap(), index);
    }

    #[gpui::test]
    async fn outer_repository_does_not_enter_submodules(cx: &mut TestAppContext) {
        let fixture = Fixture::new();
        let repository = &fixture.repository;
        let submodule = repository.join("sub");
        init(&submodule);
        fs::write(
            repository.join(".gitmodules"),
            "[submodule \"sub\"]\n\tpath = sub\n\turl = ./sub\n\tignore = none\n",
        )
        .unwrap();
        commit_all(repository);

        fs::write(submodule.join(".git/info/attributes"), "a.txt filter=x\n").unwrap();
        plain_git(
            &submodule,
            &["config", "filter.x.clean", &fixture.planted()],
        );
        fs::write(submodule.join("a.txt"), "bbbb\n").unwrap();

        for args in [
            &["status", "--porcelain=v1"][..],
            &["diff"],
            &["diff", "--numstat", "--no-renames", "HEAD"],
            &["diff", "--numstat", "--no-renames", "--cached", "HEAD"],
        ] {
            assert_eq!(
                succeeded(app_git(repository, args, cx).await),
                "",
                "{args:?}"
            );
            assert!(!fixture.take_marker(), "{args:?}");
        }

        plain_git(
            &submodule,
            &["commit", "--quiet", "--allow-empty", "--message", "new"],
        );
        fixture.take_marker();
        let status = succeeded(app_git(repository, &["status", "--porcelain=v1"], cx).await);
        assert_eq!(status, " M sub\n");
        assert!(!fixture.take_marker());
    }

    #[gpui::test]
    async fn uncontained_repository_commits_and_runs_hooks(cx: &mut TestAppContext) {
        let fixture = Fixture::new();
        fixture.planted_hook("pre-commit");
        // Containing another repository must not reach this one.
        Fixture::new().contain();

        let args = ["commit", "--quiet", "--allow-empty", "--message", "new"];
        succeeded(app_git(&fixture.repository, &args, cx).await);
        assert!(fixture.take_marker());
    }

    #[gpui::test]
    async fn contained_git_can_neither_write_nor_connect(cx: &mut TestAppContext) {
        let fixture = Fixture::new();
        fixture.contain();

        let elsewhere = fixture.root.path().join("elsewhere");
        let args = ["init", elsewhere.to_str().unwrap()];
        let output = app_git(&fixture.repository, &args, cx).await;
        assert!(!output.status.success(), "{output:?}");
        assert!(!elsewhere.exists());

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("git://{}/x", listener.local_addr().unwrap());
        let connected = Arc::new(AtomicBool::new(false));
        std::thread::spawn({
            let connected = connected.clone();
            move || {
                // Dropping the stream makes a git that did connect give up.
                for _stream in listener.incoming() {
                    connected.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
        });
        let output = app_git(&fixture.repository, &["ls-remote", &url], cx).await;
        assert!(!output.status.success(), "{output:?}");
        assert!(
            !connected.load(std::sync::atomic::Ordering::SeqCst),
            "{output:?}"
        );
    }

    #[gpui::test]
    async fn without_a_profile_git_does_not_run(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let git = Some(PathBuf::from("/usr/bin/git"));
        let mut command = sandboxed_command(Err(anyhow::anyhow!("no profile")), git);
        assert!(command.arg("--version").output().await.is_err());
    }

    #[gpui::test]
    async fn contained_git_reaches_neither_the_terminal_nor_other_programs(
        cx: &mut TestAppContext,
    ) {
        cx.executor().allow_parking();
        let fixture = Fixture::new();
        let mut victim = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let alias = format!(
            "alias.probe=!perl -e 'print getpgrp(0)'; kill -9 {}; true",
            victim.id()
        );
        let group = ["-c", "alias.probe=!perl -e 'print getpgrp(0)'", "probe"];
        let app = succeeded(app_git(&fixture.repository, &group, cx).await);
        fixture.contain();
        let contained = app_git(&fixture.repository, &["-c", &alias, "probe"], cx).await;
        let contained = succeeded(contained);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let alive = victim.try_wait().unwrap().is_none();
        victim.kill().ok();
        victim.wait().unwrap();

        assert!(!contained.trim().is_empty());
        assert_ne!(contained, app, "a session of its own has no terminal");
        assert!(alive, "it killed a program outside the sandbox");
    }

    /// A repository with a modified file and, at `lib`, a submodule entry where a repository was
    /// planted whose config leaves the marker.
    fn with_planted_submodule() -> Fixture {
        let fixture = Fixture::new();
        let repository = &fixture.repository;
        let lib = repository.join("lib");
        init(&lib);
        let head = plain_git(&lib, &["rev-parse", "HEAD"]);
        // Git compares the content, so through the filter: the size is the same as before.
        plain_git(&lib, &["config", "filter.x.clean", &fixture.planted()]);
        fs::write(lib.join(".git/info/attributes"), "a.txt filter=x\n").unwrap();
        fs::write(lib.join("a.txt"), "bbbb\n").unwrap();
        let planted = format!("echo ran > '{}'", fixture.marker.display());
        plain_git(
            &lib,
            &[
                "config",
                "remote.origin.url",
                &format!("ext::sh -c {planted}"),
            ],
        );
        fs::write(
            repository.join(".gitmodules"),
            "[submodule \"lib\"]\n\tpath = lib\n\turl = ../lib\n\tignore = none\n\tfetchRecurseSubmodules = true\n",
        )
        .unwrap();
        let entry = format!("160000,{},lib", head.trim());
        plain_git(
            repository,
            &["update-index", "--add", "--cacheinfo", &entry],
        );
        plain_git(repository, &["add", ".gitmodules"]);
        plain_git(repository, &["commit", "--quiet", "--message", "submodule"]);
        plain_git(repository, &["branch", "other"]);
        let origin = fixture.root.path().join("origin.git");
        plain_git(
            repository,
            &["init", "--quiet", "--bare", origin.to_str().unwrap()],
        );
        plain_git(
            repository,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        plain_git(repository, &["push", "--quiet", "origin", "other:other"]);
        fs::write(repository.join("a.txt"), "bbbb\n").unwrap();
        fs::remove_file(&fixture.marker).ok();
        fixture
    }

    #[gpui::test]
    async fn no_command_runs_git_inside_a_planted_submodule(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let fixture = with_planted_submodule();
        let repository = &fixture.repository;
        let real = RealGitRepository::new(
            &repository.join(".git"),
            None,
            Some("git".into()),
            cx.executor(),
        )
        .unwrap();
        real.set_trusted(true);
        let environment = Arc::new(collections::HashMap::default());
        let clean = |step: &str| assert!(!fixture.marker.exists(), "{step}");

        let paths = vec![
            crate::repository::repo_path("a.txt"),
            crate::repository::repo_path("lib"),
        ];
        real.stash_paths(paths, None, environment.clone())
            .await
            .unwrap();
        clean("stash");
        assert_eq!(
            fs::read_to_string(repository.join("a.txt")).unwrap(),
            "aaaa\n"
        );
        real.stash_apply(None, environment.clone()).await.unwrap();
        clean("stash apply");
        plain_git(repository, &["checkout", "--quiet", "--", "a.txt"]);
        real.stash_pop(None, environment.clone()).await.unwrap();
        clean("stash pop");
        assert_eq!(
            fs::read_to_string(repository.join("a.txt")).unwrap(),
            "bbbb\n"
        );

        let askpass = askpass::AskPassDelegate::new(&mut cx.to_async(), |_, _, _| {});
        let error = real
            .commit(
                "x".into(),
                None,
                CommitOptions::default(),
                askpass,
                environment,
            )
            .await
            .unwrap_err();
        assert!(error.to_string().contains("nothing to commit"), "{error}");
        clean("commit");

        real.create_archive_checkpoint().await.unwrap();
        clean("archive");
        real.change_branch("other".into()).await.unwrap();
        clean("checkout");
        succeeded(app_git(repository, &["pull", "origin", "other"], cx).await);
        clean("pull");
        plain_git(
            repository,
            &["commit", "--quiet", "--allow-empty", "--message", "newer"],
        );
        real.create_branch("from-base".into(), Some("other".into()))
            .await
            .unwrap();
        clean("create branch");
        plain_git(repository, &["reset", "--quiet"]);
        // Git stops at the first change, which must not come before the submodule.
        let unchanged = plain_git(repository, &["show", "HEAD:a.txt"]);
        fs::write(repository.join("a.txt"), unchanged).unwrap();
        assert!(real.stash_staged(None, Arc::default()).await.is_err());
        clean("stash staged");
        // Staging only which commit a submodule is on is not a change for `git stash`.
        let entry = plain_git(repository, &["rev-parse", "HEAD"]);
        let entry = format!("160000,{},other-lib", entry.trim());
        plain_git(
            repository,
            &["update-index", "--add", "--cacheinfo", &entry],
        );
        real.stash_staged(None, Arc::default()).await.ok();
        clean("stash staged submodule");
        plain_git(repository, &["reset", "--quiet"]);
        plain_git(
            repository,
            &["commit", "--quiet", "--allow-empty", "--message", "empty"],
        );
        let options = CommitOptions {
            amend: true,
            ..Default::default()
        };
        let askpass = askpass::AskPassDelegate::new(&mut cx.to_async(), |_, _, _| {});
        let amended = real.commit("x".into(), None, options, askpass, Arc::default());
        assert!(amended.await.is_err());
        clean("amend to nothing");
        // Something newer to pull on a branch of its own, so a merge, and a change to stash.
        let origin = fixture.root.path().join("origin.git");
        let clone = fixture.root.path().join("clone");
        let branch = [
            "clone",
            "--quiet",
            "--branch",
            "other",
            origin.to_str().unwrap(),
            clone.to_str().unwrap(),
        ];
        plain_git(fixture.root.path(), &branch);
        fs::write(clone.join("b.txt"), "new\n").unwrap();
        commit_all(&clone);
        plain_git(&clone, &["push", "--quiet", "origin", "other"]);
        plain_git(repository, &["checkout", "--quiet", "other"]);
        fs::write(repository.join("a.txt"), "cccc\n").unwrap();
        plain_git(repository, &["config", "pull.rebase", "false"]);
        let hook = repository.join(".git/hooks/post-merge");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(
            &hook,
            "#!/bin/sh\nenv > \"$(git rev-parse --git-dir)/hook-env\"\n",
        )
        .unwrap();
        fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        fs::remove_file(&fixture.marker).ok();
        let askpass = askpass::AskPassDelegate::new(&mut cx.to_async(), |_, _, _| {});
        real.pull(
            Some("other".into()),
            "origin".into(),
            false,
            askpass,
            Arc::default(),
            cx.to_async(),
        )
        .await
        .unwrap();
        clean("pull that merges");
        assert!(repository.join("b.txt").exists());
        let hook_env = fs::read_to_string(repository.join(".git/hook-env")).unwrap();
        assert!(hook_env.contains("=submodule.lib.ignore"), "{hook_env}");
        assert!(
            hook_env.contains("=gpg.program"),
            "no passphrase prompt: {hook_env}"
        );

        // A merge without changes of its own can still be reworded.
        let merge = [
            "merge",
            "--quiet",
            "--no-ff",
            "--strategy",
            "ours",
            "--message",
            "m",
            "from-base",
        ];
        plain_git(repository, &["branch", "--force", "from-base", "HEAD"]);
        let tree = plain_git(
            repository,
            &["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "side"],
        );
        plain_git(repository, &["branch", "--force", "from-base", tree.trim()]);
        plain_git(repository, &merge);
        fs::remove_file(&fixture.marker).ok();
        let options = CommitOptions {
            amend: true,
            ..Default::default()
        };
        let askpass = askpass::AskPassDelegate::new(&mut cx.to_async(), |_, _, _| {});
        real.commit("reworded".into(), None, options, askpass, Arc::default())
            .await
            .unwrap();
        clean("amend a merge");

        let modules = fs::read(repository.join(".gitmodules")).unwrap();
        let mut renamed = modules.clone();
        let at = modules
            .windows(5)
            .position(|part| part == b"\"lib\"")
            .unwrap();
        renamed[at + 1] = 0xff;
        fs::write(repository.join(".gitmodules"), renamed).unwrap();
        let askpass = askpass::AskPassDelegate::new(&mut cx.to_async(), |_, _, _| {});
        let pulled = real.pull(
            None,
            "origin".into(),
            false,
            askpass,
            Arc::default(),
            cx.to_async(),
        );
        assert!(
            pulled
                .await
                .unwrap_err()
                .to_string()
                .contains(".gitmodules")
        );
        fs::write(repository.join(".gitmodules"), modules).unwrap();
        clean("a name that is not UTF-8");
        plain_git(repository, &["status"]);
        assert!(fixture.marker.exists(), "the planted config does run");
    }

    #[test]
    fn a_marked_work_folder_contains_git_there_only() {
        let folder = tempfile::tempdir().unwrap();
        let (main, planted) = (folder.path().join("main"), folder.path().join("planted"));
        std::fs::create_dir_all(main.join(".git")).unwrap();
        std::fs::create_dir(&planted).unwrap();
        zenith_set_contained(&planted, true);
        assert!(is_contained(&main.join(".git"), &planted));
        assert!(!is_contained(&main.join(".git"), &main));
    }

    #[test]
    fn git_is_never_taken_from_the_repository() {
        let fixture = Fixture::new();
        let planted = fixture.repository.join("git");
        fs::write(&planted, "").unwrap();
        // Not in a repository that isn't contained either.
        let program = |git: &Path| {
            let git_directory = fixture.repository.join(".git");
            format!(
                "{:?}",
                zenith_git_command(git, &git_directory, &fixture.repository)
            )
        };
        assert!(!program(&planted).contains(planted.to_str().unwrap()));
        assert!(!program(&planted).contains("\"git\""), "a bare name");
        assert!(program(Path::new("/usr/bin/git")).contains("/usr/bin/git"));
        let search_path = std::env::join_paths([
            Path::new("."),
            Path::new(""),
            &fixture.repository,
            Path::new("/usr/bin"),
        ])
        .unwrap();
        let found = absolute_program(Path::new("git"), &search_path, &fixture.repository);
        assert_eq!(found, Some(PathBuf::from("/usr/bin/git")));
        let relative = absolute_program(Path::new("./git"), &search_path, &fixture.repository);
        // The app passes the full path it found on `PATH`.
        let planted = fixture.repository.join("planted-git");
        std::fs::write(&planted, "").unwrap();
        let link = fixture.repository.with_file_name("linked-git");
        std::os::unix::fs::symlink(&planted, &link).unwrap();
        for program in [&planted, &link] {
            assert_eq!(
                absolute_program(program, &search_path, &fixture.repository),
                None
            );
        }
        assert_eq!(relative, None);
    }
}
