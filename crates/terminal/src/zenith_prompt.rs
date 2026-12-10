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
use std::path::{Path, PathBuf};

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
fn install_zdotdir() -> Option<PathBuf> {
    install_zdotdir_in(&paths::data_dir().join("zdotdir"))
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
            std::fs::write(&path, content).ok()?;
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
        let hardening =
            "command git --no-optional-locks -c core.fsmonitor=false -c core.hooksPath=/dev/null ";
        assert_eq!(ZSHRC.matches("command git").count(), 2);
        assert_eq!(ZSHRC.matches(hardening).count(), 2);
        assert!(
            !ZSHRC.contains("/dev/null status"),
            "no prompt call may run git status: it runs filter drivers"
        );
        assert!(ZSHRC.contains("symbolic-ref --short HEAD"));
        assert!(ZSHRC.contains("${_zenith_git_prompt}"));
        for line in ZSHRC.lines().filter(|line| line.contains(" status")) {
            assert!(
                line.trim_start().starts_with("alias gs="),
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
            let base =
                std::env::temp_dir().join(format!("zenith-prompt-{name}-{}", std::process::id()));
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
        #[allow(
            clippy::disallowed_methods,
            reason = "a blocking test helper that must wait for zsh"
        )]
        fn zsh(&self, flags: &[&str], extra_env: &[(&str, &str)], command: &str) -> Option<String> {
            if !Path::new("/bin/zsh").exists() {
                eprintln!("skipped: /bin/zsh is missing");
                return None;
            }
            let output = Command::new("/bin/zsh")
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
        let sandbox = Sandbox::new("leak");
        let Some(out) = sandbox.zsh(&["-i"], &[], "/bin/zsh -c 'print -r -- $+ZDOTDIR'") else {
            return;
        };
        assert_eq!(out, "0");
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
}
