//! Zenith: the built-in zsh prompt for local terminals (macOS). Zsh reads its startup files from
//! `ZDOTDIR`, so Zenith writes four small files into a private directory under the data dir and
//! points `ZDOTDIR` there. Each file runs the user's real file with `ZDOTDIR` unset, so nothing
//! leaks to child shells and no user file is ever changed; `zshrc.zsh` adds the prompt only when
//! the user's own setup has none. Upstream's `terminal.rs` calls `enabled` and `apply`.

use collections::HashMap;
use gpui::App;
use settings::{SettingsStore, ZenithTerminalPrompt};
use task::Shell;

#[cfg(target_os = "macos")]
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[cfg(target_os = "macos")]
const ZSHENV: &str = include_str!("zenith_prompt/zshenv.zsh");
#[cfg(target_os = "macos")]
const ZPROFILE: &str = include_str!("zenith_prompt/zprofile.zsh");
#[cfg(target_os = "macos")]
const ZSHRC: &str = include_str!("zenith_prompt/zshrc.zsh");
#[cfg(target_os = "macos")]
const ZLOGIN: &str = include_str!("zenith_prompt/zlogin.zsh");

/// `zenith.terminal.prompt` is not `"off"` (default `"auto"`).
pub fn enabled(cx: &App) -> bool {
    cx.try_global::<SettingsStore>()
        .and_then(|store| {
            store
                .merged_settings()
                .zenith
                .as_ref()?
                .terminal
                .as_ref()?
                .prompt
        })
        .is_none_or(|prompt| prompt == ZenithTerminalPrompt::Auto)
}

/// Points `ZDOTDIR` at Zenith's files. `eligible` is: not a task, not remote, has a pty.
/// Does nothing when the setting is off, the user already has a `ZDOTDIR` (theirs wins), or the
/// shell is not zsh.
pub fn apply(env: &mut HashMap<String, String>, enabled: bool, shell: &Shell, eligible: bool) {
    // A split pane clones the env of its parent, which may still hold Zenith's own ZDOTDIR:
    // drop it so "off" stays off; "auto" puts it back below.
    #[cfg(target_os = "macos")]
    if env
        .get("ZDOTDIR")
        .is_some_and(|dir| Path::new(dir) == zdotdir_path())
    {
        env.remove("ZDOTDIR");
    }
    #[cfg(target_os = "macos")]
    if enabled
        && eligible
        && is_zsh(shell)
        && !env.contains_key("ZDOTDIR")
        && std::env::var_os("ZDOTDIR").is_none()
        && let Some(zdotdir) = install_zdotdir()
    {
        env.insert(
            "ZDOTDIR".to_string(),
            zdotdir.to_string_lossy().into_owned(),
        );
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (env, enabled, shell, eligible);
}

/// Whether the shell that will start is zsh, by program name. `Shell::System` is `$SHELL` (Zed
/// loads it from the passwd entry at startup), the same value the pty falls back to.
#[cfg(target_os = "macos")]
fn is_zsh(shell: &Shell) -> bool {
    let program = match shell {
        Shell::System => util::shell::get_system_shell(),
        Shell::Program(program) => program.clone(),
        Shell::WithArguments { program, .. } => program.clone(),
    };
    Path::new(&program)
        .file_name()
        .is_some_and(|name| name == "zsh")
}

#[cfg(target_os = "macos")]
fn zdotdir_path() -> PathBuf {
    paths::data_dir().join("zdotdir")
}

#[cfg(target_os = "macos")]
fn install_zdotdir() -> Option<PathBuf> {
    install_zdotdir_in(&zdotdir_path())
}

/// Writes the zsh files into `dir` (private to the user). Returns `None` when `dir` is a symlink
/// or not ours, so no one else can plant startup files that the shell would source.
#[cfg(target_os = "macos")]
fn install_zdotdir_in(dir: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .ok()?;
    let meta = std::fs::symlink_metadata(dir).ok()?;
    // SAFETY: geteuid has no preconditions.
    let euid = unsafe { libc::geteuid() };
    if meta.file_type().is_symlink() || !meta.is_dir() || meta.uid() != euid {
        return None;
    }
    if meta.permissions().mode() & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).ok()?;
    }
    let dir = dir.to_path_buf();
    let files: [(&str, &str); 4] = [
        (".zshenv", ZSHENV),
        (".zprofile", ZPROFILE),
        (".zlogin", ZLOGIN),
        (".zshrc", ZSHRC),
    ];
    for (name, content) in files {
        let path = dir.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(content) {
            // Rename over the target so a shell starting right now never reads a half-written file.
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let tmp = dir.join(format!("{name}.tmp{}-{n}", std::process::id()));
            if std::fs::write(&tmp, content)
                .and_then(|()| std::fs::rename(&tmp, &path))
                .is_err()
            {
                std::fs::remove_file(&tmp).ok();
                return None;
            }
        }
    }
    Some(dir)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn zshrc_hardens_every_git_call() {
        let hardening = "\"$_zenith_git\" --no-optional-locks -c core.fsmonitor=false -c core.hooksPath=/dev/null ";
        assert_eq!(ZSHRC.matches("--no-optional-locks").count(), 2);
        assert_eq!(ZSHRC.matches(hardening).count(), 2);
        assert!(
            !ZSHRC.contains("command git"),
            "git must not resolve through PATH"
        );
        assert!(
            !ZSHRC.contains("/dev/null status"),
            "no prompt call may run git status: it runs filter drivers"
        );
        assert!(ZSHRC.contains("symbolic-ref --short HEAD"));
        assert!(ZSHRC.contains("${_zenith_git_prompt}"));
        for line in ZSHRC.lines().filter(|line| line.contains(" status")) {
            assert!(
                line.contains("alias gs='git status'"),
                "only the gs alias may mention git status: {line}"
            );
        }
        assert!(!ZSHRC.contains("/tmp"));
        assert!(!ZSHRC.contains("TMPDIR"));
    }

    #[test]
    fn zdotdir_is_private_and_refuses_symlinks() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!("zenith-zdotdir-test-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();

        let dir = base.join("zdotdir");
        assert_eq!(install_zdotdir_in(&dir), Some(dir.clone()));
        let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        for (name, content) in [
            (".zshenv", ZSHENV),
            (".zprofile", ZPROFILE),
            (".zshrc", ZSHRC),
            (".zlogin", ZLOGIN),
        ] {
            assert_eq!(std::fs::read_to_string(dir.join(name)).unwrap(), content);
        }

        let target = base.join("elsewhere");
        std::fs::create_dir_all(&target).unwrap();
        let link = base.join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(install_zdotdir_in(&link), None);
        assert!(!target.join(".zshrc").exists());

        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_loose_zdotdir_is_tightened_to_0700() {
        use std::os::unix::fs::PermissionsExt;
        let base =
            std::env::temp_dir().join(format!("zenith-zdotdir-loose-{}", std::process::id()));
        let dir = base.join("zdotdir");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(install_zdotdir_in(&dir), Some(dir.clone()));
        let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|name| !name.contains(".tmp")), "{names:?}");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_split_pane_env_with_zenith_zdotdir_is_cleaned_when_off() {
        let zsh = Shell::Program("/bin/zsh".to_string());
        let mut env = HashMap::default();
        env.insert(
            "ZDOTDIR".to_string(),
            zdotdir_path().to_string_lossy().into_owned(),
        );
        env.insert("KEEP".to_string(), "1".to_string());
        apply(&mut env, false, &zsh, true);
        assert_eq!(env.get("ZDOTDIR"), None);
        assert_eq!(env.get("KEEP").map(String::as_str), Some("1"));
    }

    #[test]
    fn only_zsh_programs_count() {
        for (program, expected) in [
            ("/bin/zsh", true),
            ("zsh", true),
            ("/opt/homebrew/bin/zsh", true),
            ("/bin/bash", false),
            ("/opt/homebrew/bin/fish", false),
            ("/bin/zshell", false),
        ] {
            assert_eq!(
                is_zsh(&Shell::Program(program.to_string())),
                expected,
                "{program}"
            );
        }
        let with_args = Shell::WithArguments {
            program: "/bin/zsh".to_string(),
            args: vec!["-l".to_string()],
            title_override: None,
        };
        assert!(is_zsh(&with_args));
    }

    #[test]
    fn setting_defaults_to_auto_in_default_json() {
        let defaults: settings::SettingsContent =
            settings::parse_json_with_comments(&settings::default_settings()).unwrap();
        let terminal = defaults.zenith.unwrap().terminal.unwrap();
        assert_eq!(terminal.prompt, Some(ZenithTerminalPrompt::Auto));
    }

    #[test]
    fn user_zdotdir_off_setting_eligibility_and_shell_leave_env_alone() {
        let zsh = Shell::Program("/bin/zsh".to_string());
        let bash = Shell::Program("/bin/bash".to_string());
        let mut env = HashMap::default();
        apply(&mut env, false, &zsh, true);
        apply(&mut env, true, &zsh, false);
        apply(&mut env, true, &bash, true);
        assert!(env.is_empty());
        let mut theirs = HashMap::default();
        theirs.insert("ZDOTDIR".to_string(), "/theirs".to_string());
        apply(&mut theirs, true, &zsh, true);
        assert_eq!(theirs.get("ZDOTDIR").map(String::as_str), Some("/theirs"));
    }

    struct Sandbox {
        base: PathBuf,
        home: PathBuf,
        zdotdir: PathBuf,
    }

    impl Sandbox {
        fn new(name: &str) -> Self {
            // Canonical, so a path under HOME shows as `~/..` (macOS temp dirs are symlinked).
            let tmp = std::env::temp_dir().canonicalize().unwrap();
            let base = tmp.join(format!("zenith-prompt-{name}-{}", std::process::id()));
            std::fs::remove_dir_all(&base).ok();
            let home = base.join("home");
            std::fs::create_dir_all(&home).unwrap();
            let zdotdir = install_zdotdir_in(&base.join("zdotdir")).unwrap();
            Self {
                base,
                home,
                zdotdir,
            }
        }

        fn write(&self, rel: &str, content: &str) {
            let path = self.home.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }

        /// Runs zsh with a clean environment, so nothing of the developer's shell leaks in.
        /// `None` when there is no zsh to run.
        fn zsh(&self, flags: &[&str], extra_env: &[(&str, &str)], command: &str) -> Option<String> {
            self.zsh_in(&self.home, flags, extra_env, command)
        }

        /// Like `zsh`, started in `cwd` (a terminal opens in the project directory).
        #[allow(
            clippy::disallowed_methods,
            reason = "a blocking test helper that must wait for zsh"
        )]
        fn zsh_in(
            &self,
            cwd: &Path,
            flags: &[&str],
            extra_env: &[(&str, &str)],
            command: &str,
        ) -> Option<String> {
            if !Path::new("/bin/zsh").exists() {
                eprintln!("skipped: /bin/zsh is missing");
                return None;
            }
            let output = Command::new("/bin/zsh")
                .current_dir(cwd)
                .args(flags)
                .args(["-c", command])
                .env_clear()
                .env("PATH", "/usr/bin:/bin")
                .env("TERM", "dumb")
                .env("HOME", &self.home)
                .env("ZDOTDIR", &self.zdotdir)
                .envs(extra_env.iter().copied())
                .stdin(Stdio::null())
                .output()
                .unwrap();
            Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.base).ok();
        }
    }

    const REPORT: &str = "print -r -- $HISTFILE $+ZDOTDIR $_zenith_prompt";

    #[test]
    fn empty_home_gets_the_prompt_and_the_real_history_file() {
        let sandbox = Sandbox::new("empty");
        let Some(out) = sandbox.zsh(&["-i"], &[], REPORT) else {
            return;
        };
        let home = sandbox.home.display();
        assert_eq!(out, format!("{home}/.zsh_history 0 on"));
    }

    #[test]
    fn own_prompt_or_framework_switches_ours_off() {
        for (name, zshrc, env) in [
            ("prompt", "PROMPT='mine> '\n", vec![]),
            ("rprompt", "RPROMPT='mine'\n", vec![]),
            ("starship", "", vec![("STARSHIP_SHELL", "x")]),
            ("omz", "", vec![("ZSH", "x")]),
            ("p10k_var", "POWERLEVEL9K_MODE=nerdfont\n", vec![]),
            ("p10k_fn", "p10k() { :; }\n", vec![]),
            ("pure", "", vec![("PURE_PROMPT_SYMBOL", "x")]),
            ("spaceship", "", vec![("SPACESHIP_VERSION", "4")]),
            ("prezto", "pmodload() { :; }\n", vec![]),
        ] {
            let sandbox = Sandbox::new(name);
            sandbox.write(".zshrc", zshrc);
            let Some(out) = sandbox.zsh(&["-i"], &env, REPORT) else {
                return;
            };
            let home = sandbox.home.display();
            assert_eq!(out, format!("{home}/.zsh_history 0 off"), "{name}");
        }
    }

    #[test]
    fn unrelated_zshrc_keeps_the_prompt_on_and_user_files_run() {
        let sandbox = Sandbox::new("unrelated");
        sandbox.write(".zshrc", "export FOO=1\ntouch \"$HOME/zshrc-ran\"\n");
        let Some(out) = sandbox.zsh(&["-i"], &[], REPORT) else {
            return;
        };
        assert!(out.ends_with(" 0 on"), "{out}");
        assert!(sandbox.home.join("zshrc-ran").exists());
    }

    #[test]
    fn zdotdir_does_not_reach_child_shells() {
        for (name, flags) in [
            ("leak-i", vec!["-i"]),
            ("leak-plain", vec![]),
            ("leak-l", vec!["-l"]),
        ] {
            let sandbox = Sandbox::new(name);
            let Some(out) = sandbox.zsh(&flags, &[], "/bin/zsh -c 'print -r -- $+ZDOTDIR'") else {
                return;
            };
            assert_eq!(out, "0", "{name}");
        }
    }

    #[test]
    fn user_files_see_zdotdir_unset_in_a_login_shell() {
        let sandbox = Sandbox::new("login");
        for file in [".zshenv", ".zprofile", ".zshrc", ".zlogin"] {
            sandbox.write(
                file,
                &format!(
                    "print -r -- \"${{+ZDOTDIR}}:${{ZDOTDIR:-$HOME}}\" >> \"$HOME/seen{file}\"\n"
                ),
            );
        }
        let Some(out) = sandbox.zsh(&["-l", "-i"], &[], REPORT) else {
            return;
        };
        let home = sandbox.home.display();
        assert_eq!(out, format!("{home}/.zsh_history 0 on"));
        for file in [".zshenv", ".zprofile", ".zshrc", ".zlogin"] {
            let seen = std::fs::read_to_string(sandbox.home.join(format!("seen{file}")))
                .unwrap_or_default();
            assert_eq!(seen, format!("0:{home}\n"), "{file}");
        }
    }

    #[test]
    fn a_zdotdir_from_the_users_zshenv_wins() {
        let sandbox = Sandbox::new("userdots");
        sandbox.write(".zshenv", "export ZDOTDIR=\"$HOME/dots\"\n");
        sandbox.write("dots/.zshrc", "touch \"$HOME/their-zshrc-ran\"\n");
        let Some(out) = sandbox.zsh(&["-i"], &[], "print -r -- \"[$_zenith_prompt]\"") else {
            return;
        };
        assert_eq!(out, "[]");
        assert!(sandbox.home.join("their-zshrc-ran").exists());
    }

    #[test]
    fn history_sizes_are_only_ever_raised() {
        for (name, zshrc, expected) in [
            ("hs-none", "", "10000 10000"),
            ("hs-big", "SAVEHIST=50000\nHISTSIZE=60000\n", "60000 50000"),
            ("hs-save-only", "SAVEHIST=50000\n", "50000 50000"),
            ("hs-small", "SAVEHIST=5000\nHISTSIZE=20000\n", "20000 10000"),
        ] {
            let sandbox = Sandbox::new(name);
            sandbox.write(".zshrc", zshrc);
            let Some(out) = sandbox.zsh(&["-i"], &[], "print -r -- $HISTSIZE $SAVEHIST") else {
                return;
            };
            assert_eq!(out, expected, "{name}");
        }
    }

    #[test]
    fn the_users_own_aliases_bindings_and_styles_stay() {
        let sandbox = Sandbox::new("keep");
        std::fs::create_dir_all(sandbox.home.join("bin")).unwrap();
        let fake_gs = sandbox.home.join("bin/gs");
        std::fs::write(&fake_gs, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(
            &fake_gs,
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
        sandbox.write(
            ".zshrc",
            "alias ll='ls -l'\nbindkey '^[[A' beginning-of-line\nzstyle ':completion:*' menu no\n",
        );
        let path = format!("{}/bin:/usr/bin:/bin", sandbox.home.display());
        let report = "alias ll; alias la; print -r -- ${+aliases[gs]}; bindkey '^[[A'; \
                      bindkey '^[[B'; zstyle -s ':completion:*' menu m; print -r -- $m";
        let Some(out) = sandbox.zsh(&["-i"], &[("PATH", &path)], report) else {
            return;
        };
        assert_eq!(
            out,
            "ll='ls -l'\nla='ls -lAh'\n0\n\"^[[A\" beginning-of-line\n\"^[[B\" history-search-forward\nno"
        );
    }

    #[test]
    fn defaults_apply_when_the_user_defined_nothing() {
        let sandbox = Sandbox::new("defaults");
        let report = "alias ll; alias gs; bindkey '^[[A'; zstyle -s ':completion:*' menu m; \
                      print -r -- $m";
        let Some(out) = sandbox.zsh(&["-i"], &[], report) else {
            return;
        };
        assert_eq!(
            out,
            "ll='ls -lah'\ngs='git status'\n\"^[[A\" history-search-backward\nselect"
        );
    }

    /// A temp repo whose branch is `branch`, made with the system git by absolute path. `None`
    /// (after saying so) when that git does not work here.
    fn make_repo(sandbox: &Sandbox, branch: &str) -> Option<PathBuf> {
        let usable = sandbox.zsh(
            &["-f"],
            &[],
            "/usr/bin/git --version >/dev/null 2>&1 && print ok",
        );
        if usable.as_deref() != Some("ok") {
            eprintln!("skipped: /usr/bin/git is not usable");
            return None;
        }
        let repo = sandbox.base.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let sh = format!(
            "/usr/bin/git init -q '{0}' && /usr/bin/git -C '{0}' symbolic-ref HEAD 'refs/heads/{1}'",
            repo.display(),
            branch
        );
        sandbox.zsh(&["-f"], &[], &sh);
        let head = std::fs::read_to_string(repo.join(".git/HEAD")).unwrap_or_default();
        assert_eq!(head, format!("ref: refs/heads/{branch}\n"));
        Some(repo)
    }

    const ARROW: char = '\u{e0b0}';
    const BRANCH: char = '\u{e0a0}';
    const APPLE: char = '\u{f179}';
    const FOLDER: char = '\u{f07c}';

    fn strip_ansi(text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    /// Runs `setup` (which may `cd`), then the precmd hook, then `after`, and returns the left
    /// prompt as `print -P` shows it, colours removed, between `<` and `>` (zsh output is trimmed).
    fn left_prompt(sandbox: &Sandbox, cwd: &Path, setup: &str, after: &str) -> Option<String> {
        let command = format!("{setup}; _zenith_precmd; {after}; print -rP -- \"<$PROMPT>\"");
        let out = sandbox.zsh_in(cwd, &["-i"], &[("TERM", "xterm-256color")], &command)?;
        Some(strip_ansi(&out))
    }

    fn git(sandbox: &Sandbox, args: &str) {
        sandbox.zsh(
            &["-f"],
            &[],
            &format!("/usr/bin/git -c user.name=t -c user.email=t@t {args}"),
        );
    }

    fn write_stash_log(repo: &Path, lines: usize) {
        let log = repo.join(".git/logs/refs");
        std::fs::create_dir_all(&log).unwrap();
        std::fs::write(
            log.join("stash"),
            "0 1 t <t@t> 1 +0000\tWIP\n".repeat(lines),
        )
        .unwrap();
    }

    #[test]
    fn outside_a_repo_the_prompt_is_apple_and_path_only() {
        let sandbox = Sandbox::new("plain");
        let cwd = sandbox.home.join("proj");
        std::fs::create_dir_all(&cwd).unwrap();
        let Some(out) = left_prompt(&sandbox, &cwd, ":", ":") else {
            return;
        };
        assert_eq!(out, format!("< {APPLE} {ARROW} {FOLDER} ~/proj {ARROW} >"));
        let raw = sandbox.zsh_in(
            &cwd,
            &["-i"],
            &[],
            "_zenith_precmd; print -r -- \"[$_zenith_git_prompt]\"",
        );
        assert_eq!(raw.as_deref(), Some("[]"));
    }

    #[test]
    fn a_repo_shows_branch_and_stash_count() {
        let sandbox = Sandbox::new("stash");
        let Some(repo) = make_repo(&sandbox, "staging") else {
            return;
        };
        let Some(none) = left_prompt(&sandbox, &repo, ":", ":") else {
            return;
        };
        assert!(
            none.ends_with(&format!("{ARROW} {BRANCH} staging {ARROW} >")),
            "{none}"
        );
        assert!(!none.contains('*'), "{none}");

        write_stash_log(&repo, 3);
        let Some(three) = left_prompt(&sandbox, &repo, ":", ":") else {
            return;
        };
        assert!(
            three.ends_with(&format!("{ARROW} {BRANCH} staging *3 {ARROW} >")),
            "{three}"
        );
        let raw = sandbox.zsh_in(
            &repo,
            &["-i"],
            &[],
            "_zenith_precmd; print -r -- $_zenith_git_prompt",
        );
        assert!(raw.is_some_and(|raw| raw.starts_with("%K{178}%F{31}")));
    }

    #[test]
    fn a_detached_head_shows_seven_characters_of_the_hash() {
        let sandbox = Sandbox::new("detached");
        let Some(repo) = make_repo(&sandbox, "main") else {
            return;
        };
        // git itself prints 12 characters here: the prompt must cut to 7.
        git(
            &sandbox,
            &format!("-C '{}' config core.abbrev 12", repo.display()),
        );
        git(
            &sandbox,
            &format!("-C '{}' commit -q --allow-empty -m x", repo.display()),
        );
        git(
            &sandbox,
            &format!("-C '{}' checkout -q --detach", repo.display()),
        );
        let hash = sandbox
            .zsh(
                &["-f"],
                &[],
                &format!("/usr/bin/git -C '{}' rev-parse HEAD", repo.display()),
            )
            .unwrap_or_default();
        assert_eq!(hash.len(), 40, "{hash}");
        let Some(out) = left_prompt(&sandbox, &repo, ":", ":") else {
            return;
        };
        assert!(
            out.ends_with(&format!("{BRANCH} {} {ARROW} >", &hash[..7])),
            "{out}"
        );
    }

    #[test]
    fn a_worktree_counts_the_stashes_of_the_common_dir() {
        let sandbox = Sandbox::new("worktree");
        let Some(repo) = make_repo(&sandbox, "main") else {
            return;
        };
        git(
            &sandbox,
            &format!("-C '{}' commit -q --allow-empty -m x", repo.display()),
        );
        let wt = sandbox.base.join("wt");
        git(
            &sandbox,
            &format!(
                "-C '{}' worktree add -q '{}' -b feature",
                repo.display(),
                wt.display()
            ),
        );
        assert!(wt.join(".git").is_file());
        write_stash_log(&repo, 2);
        let Some(out) = left_prompt(&sandbox, &wt, ":", ":") else {
            return;
        };
        assert!(
            out.ends_with(&format!("{BRANCH} feature *2 {ARROW} >")),
            "{out}"
        );
    }

    #[test]
    fn a_percent_in_a_branch_name_prints_as_itself() {
        let sandbox = Sandbox::new("percent");
        let Some(repo) = make_repo(&sandbox, "a%Fb") else {
            return;
        };
        let command = format!(
            "cd '{}' && _zenith_precmd && print -r -- $_zenith_git_prompt && print -rP -- $_zenith_git_prompt",
            repo.display()
        );
        let Some(out) = sandbox.zsh(&["-i"], &[("TERM", "xterm-256color")], &command) else {
            return;
        };
        let lines: Vec<_> = out.lines().collect();
        assert!(
            lines
                .first()
                .is_some_and(|raw| raw.ends_with(&format!("{BRANCH} a%%Fb "))),
            "{lines:?}"
        );
        assert!(
            lines.get(1).is_some_and(|shown| strip_ansi(shown)
                .trim_end()
                .ends_with(&format!("{BRANCH} a%Fb"))),
            "{lines:?}"
        );
    }

    #[test]
    fn repo_and_path_text_is_never_expanded() {
        let sandbox = Sandbox::new("inject");
        let branch = "a$(touch${IFS}P1)`touch${IFS}P2`%F{r}";
        // Well under the 40-character branch cap, so nothing here depends on the cut.
        assert!(branch.len() < 40);
        let Some(repo) = make_repo(&sandbox, branch) else {
            return;
        };
        let dir = repo.join("s$(touch${IFS}P3)%F{r}");
        std::fs::create_dir_all(&dir).unwrap();
        let Some(out) = left_prompt(&sandbox, &dir, "COLUMNS=200", ":") else {
            return;
        };
        assert!(out.contains(&format!("{BRANCH} {branch} ")), "{out}");
        assert!(out.contains("/s$(touch${IFS}P3)%F{r} "), "{out}");
        for marker in ["P1", "P2", "P3"] {
            for place in [&dir, &repo, &sandbox.home] {
                assert!(!place.join(marker).exists(), "{marker} ran in {place:?}");
            }
        }
        // The prompt strings themselves are fixed text: repo text only ever sits in variables.
        let fixed = sandbox.zsh_in(&dir, &["-i"], &[], "print -r -- $PROMPT $RPROMPT");
        assert!(fixed.is_some_and(|fixed| !fixed.contains("touch")));
    }

    #[test]
    fn a_huge_stash_log_without_newlines_does_not_hang_the_prompt() {
        let sandbox = Sandbox::new("huge");
        let Some(repo) = make_repo(&sandbox, "main") else {
            return;
        };
        let log = repo.join(".git/logs/refs");
        std::fs::create_dir_all(&log).unwrap();
        // Three real lines first, then a 64 MiB blob with no newline: the count must still be 3.
        let mut content = "0 1 t <t@t> 1 +0000\tWIP\n".repeat(3).into_bytes();
        content.extend(vec![b'a'; 64 << 20]);
        std::fs::write(log.join("stash"), content).unwrap();
        // A watchdog kills the precmd job after 5 s: a hang shows as rc=137.
        let out = sandbox.zsh_in(
            &repo,
            &["-i"],
            &[],
            "{ _zenith_precmd; print -r -- $_zenith_git_prompt } & p=$!; { sleep 5; kill -9 $p } >/dev/null 2>&1 & w=$!; wait $p; r=$?; kill $w 2>/dev/null; print -r -- rc=$r",
        );
        let Some(out) = out else {
            return;
        };
        let lines: Vec<_> = out.lines().collect();
        assert!(
            lines
                .first()
                .is_some_and(|shown| shown.trim_end().ends_with(" main *3")),
            "{out:?}"
        );
        assert_eq!(lines.last(), Some(&"rc=0"), "{out:?}");
    }

    #[test]
    fn the_stash_count_stops_at_99() {
        let sandbox = Sandbox::new("cap");
        let Some(repo) = make_repo(&sandbox, "main") else {
            return;
        };
        // Real reflog lines are ~200 bytes: 120 of them must still count to the cap.
        let log = repo.join(".git/logs/refs");
        std::fs::create_dir_all(&log).unwrap();
        std::fs::write(
            log.join("stash"),
            format!("{}\n", "x".repeat(199)).repeat(120),
        )
        .unwrap();
        let Some(out) = left_prompt(&sandbox, &repo, ":", ":") else {
            return;
        };
        assert!(
            out.ends_with(&format!("{BRANCH} main *99 {ARROW} >")),
            "{out}"
        );
    }

    #[test]
    fn the_precmd_hook_leaves_reply_alone() {
        let sandbox = Sandbox::new("reply");
        let Some(repo) = make_repo(&sandbox, "main") else {
            return;
        };
        write_stash_log(&repo, 2);
        let out = sandbox.zsh_in(
            &repo,
            &["-i"],
            &[],
            "REPLY=keep; _zenith_precmd; print -r -- $REPLY",
        );
        let Some(out) = out else {
            return;
        };
        assert_eq!(out, "keep");
    }

    #[test]
    fn control_characters_in_a_directory_name_never_reach_the_prompt() {
        let sandbox = Sandbox::new("cntrl");
        let dir = sandbox.home.join("a\u{1b}]0;x\u{7}b\nc");
        std::fs::create_dir_all(&dir).unwrap();
        let out = sandbox.zsh_in(
            &dir,
            &["-i"],
            &[],
            "COLUMNS=200; _zenith_precmd; print -r -- $_zenith_dir",
        );
        let Some(out) = out else {
            return;
        };
        // zsh itself shows ESC as ^[ and BEL as ^G; the script replaces any control byte left over.
        assert!(out.ends_with("a^[]0;x^Gb\\nc%b"), "{out:?}");
        assert!(!out.chars().any(char::is_control), "{out:?}");
    }

    #[test]
    fn an_exclamation_mark_is_doubled_only_under_prompt_bang() {
        for (name, option, expected) in [
            ("bang-off", ":", "a!b"),
            ("bang-on", "setopt PROMPT_BANG", "a!!b"),
        ] {
            let sandbox = Sandbox::new(name);
            let Some(repo) = make_repo(&sandbox, "a!b") else {
                return;
            };
            let command = format!("{option}; _zenith_precmd; print -r -- $_zenith_git_prompt");
            let Some(out) = sandbox.zsh_in(&repo, &["-i"], &[], &command) else {
                return;
            };
            assert!(
                out.ends_with(&format!("{BRANCH} {expected}")),
                "{name}: {out:?}"
            );
        }
    }

    #[test]
    fn a_long_path_is_cut_in_the_middle_to_fit_half_the_width() {
        let sandbox = Sandbox::new("long");
        let cwd = sandbox.home.join("aaaa/bbbb/cccc/dddd/eeee/ffff/gggg");
        std::fs::create_dir_all(&cwd).unwrap();
        for (columns, expected) in [
            (200, "~/aaaa/bbbb/cccc/dddd/eeee/ffff/gggg"),
            (60, "~/\u{2026}/ffff/gggg"),
            (30, "\u{2026}/gggg"),
        ] {
            let Some(out) = left_prompt(&sandbox, &cwd, &format!("COLUMNS={columns}"), ":") else {
                return;
            };
            assert_eq!(
                out,
                format!("< {APPLE} {ARROW} {FOLDER} {expected} {ARROW} >"),
                "{columns}"
            );
        }
    }

    #[test]
    fn the_right_prompt_shows_the_result_and_a_clock() {
        let sandbox = Sandbox::new("right");
        let command = "_zenith_precmd; false; print -rP -- \"<$RPROMPT>\"; true; print -rP -- \"<$RPROMPT>\"; print -r -- $RPROMPT";
        let Some(out) = sandbox.zsh(&["-i"], &[("TERM", "xterm-256color")], command) else {
            return;
        };
        let lines: Vec<_> = out.lines().map(strip_ansi).collect();
        assert_eq!(
            lines.get(2).map(String::as_str),
            Some(
                "%(?:%F{70}\u{2714}:%F{196}\u{2718} %?) %F{254}\u{e0b2}%K{254}%F{0} %D{%I:%M:%S %p} \u{f017} %k%f"
            )
        );
        let failed = lines.first().cloned().unwrap_or_default();
        let ok = lines.get(1).cloned().unwrap_or_default();
        assert!(failed.starts_with("<\u{2718} 1 \u{e0b2} "), "{failed}");
        assert!(ok.starts_with("<\u{2714} \u{e0b2} "), "{ok}");
        // 12-hour clock "hh:mm:ss AM|PM" then the clock glyph.
        let clock = ok
            .trim_end_matches(" \u{f017} >")
            .rsplit(' ')
            .take(2)
            .collect::<Vec<_>>();
        let (ampm, time) = (
            clock.first().copied().unwrap_or(""),
            clock.get(1).copied().unwrap_or(""),
        );
        assert!(ampm == "AM" || ampm == "PM", "{ok}");
        let shape: String = time
            .chars()
            .map(|c| if c.is_ascii_digit() { '9' } else { c })
            .collect();
        assert_eq!(shape, "99:99:99", "{ok}");
    }

    #[test]
    fn a_user_prompt_is_left_alone_even_with_powerlevel10k_settings() {
        let sandbox = Sandbox::new("p10k-alone");
        sandbox.write(
            ".zshrc",
            "POWERLEVEL9K_MODE=nerdfont\nPROMPT='mine> '\nRPROMPT='right'\n",
        );
        let Some(out) = sandbox.zsh(
            &["-i"],
            &[],
            "print -r -- $PROMPT $RPROMPT ${+functions[_zenith_precmd]} $_zenith_prompt",
        ) else {
            return;
        };
        assert_eq!(out, "mine>  right 0 off");
    }

    #[test]
    fn the_glyph_bytes_in_the_script_match_their_codepoints() {
        for (name, ch) in [
            ("arrow", '\u{e0b0}'),
            ("larrow", '\u{e0b2}'),
            ("branch", '\u{e0a0}'),
            ("apple", '\u{f179}'),
            ("folder", '\u{f07c}'),
            ("clock", '\u{f017}'),
        ] {
            let mut buf = [0u8; 4];
            let escaped: String = ch
                .encode_utf8(&mut buf)
                .bytes()
                .map(|b| format!("\\x{b:02x}"))
                .collect();
            assert!(
                ZSHRC.contains(&format!("_zenith_g_{name}=$'{escaped}'")),
                "{name} {escaped}"
            );
        }
    }

    #[test]
    fn git_is_never_found_through_a_relative_or_empty_path_entry() {
        use std::os::unix::fs::PermissionsExt;
        let sandbox = Sandbox::new("relgit");
        let Some(repo) = make_repo(&sandbox, "main") else {
            return;
        };
        std::fs::create_dir_all(repo.join("bin")).unwrap();
        // One fake git for a relative entry ("./bin"), one for an empty entry (the cwd).
        for (fake, mark) in [("bin/git", "bin-git-ran"), ("git", "cwd-git-ran")] {
            let fake = repo.join(fake);
            let marker = sandbox.base.join(mark);
            let script = format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display());
            std::fs::write(&fake, script).unwrap();
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let command = format!(
            "cd '{}' && _zenith_precmd && print -r -- $_zenith_git $_zenith_git_prompt",
            repo.display()
        );
        for path in ["./bin::/usr/bin:/bin", ":/usr/bin:/bin", "/usr/bin:/bin:"] {
            let Some(out) = sandbox.zsh_in(&repo, &["-i"], &[("PATH", path)], &command) else {
                return;
            };
            assert!(
                out.starts_with("/usr/bin/git ") && out.ends_with(" main"),
                "{path}: {out}"
            );
            for mark in ["bin-git-ran", "cwd-git-ran"] {
                assert!(!sandbox.base.join(mark).exists(), "{mark} with PATH={path}");
            }
        }
    }

    #[test]
    fn saving_stays_off_when_the_user_turned_it_off() {
        let sandbox = Sandbox::new("save-off");
        sandbox.write(".zshrc", "SAVEHIST=0\n");
        let report = "print -r -- $SAVEHIST $HISTSIZE ${options[sharehistory]} $HISTFILE";
        let Some(out) = sandbox.zsh(&["-i"], &[], report) else {
            return;
        };
        let home = sandbox.home.display();
        assert_eq!(out, format!("0 2000 off {home}/.zsh_history"));

        let sandbox = Sandbox::new("file-unset");
        sandbox.write(".zshrc", "unset HISTFILE\n");
        let report = "print -r -- ${+HISTFILE} $HISTSIZE ${options[sharehistory]} $_zenith_prompt";
        let Some(out) = sandbox.zsh(&["-i"], &[], report) else {
            return;
        };
        assert_eq!(out, "0 2000 off on");
    }

    #[test]
    fn a_failed_install_leaves_no_temp_file() {
        let base = std::env::temp_dir().join(format!("zenith-zdotdir-fail-{}", std::process::id()));
        let dir = base.join("zdotdir");
        // A directory where a file belongs: writing the temp file works, the rename cannot.
        std::fs::create_dir_all(dir.join(".zshrc")).unwrap();
        assert_eq!(install_zdotdir_in(&dir), None);
        let mut names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, [".zlogin", ".zprofile", ".zshenv", ".zshrc"]);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn an_existing_symlink_is_replaced_not_written_through() {
        let base = std::env::temp_dir().join(format!("zenith-zdotdir-link-{}", std::process::id()));
        let dir = base.join("zdotdir");
        std::fs::create_dir_all(&dir).unwrap();
        let outside = base.join("outside");
        std::fs::write(&outside, "mine\n").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join(".zshrc")).unwrap();
        assert_eq!(install_zdotdir_in(&dir), Some(dir.clone()));
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "mine\n");
        let meta = std::fs::symlink_metadata(dir.join(".zshrc")).unwrap();
        assert!(meta.file_type().is_file());
        assert_eq!(std::fs::read_to_string(dir.join(".zshrc")).unwrap(), ZSHRC);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
