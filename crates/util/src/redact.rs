use std::sync::LazyLock;

static REDACT_REGEX: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r#"([A-Z_][A-Z0-9_]*)=("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|\S+)"#).unwrap()
});

/// Whether a given environment variable name should have its value redacted
pub fn should_redact(env_var_name: &str) -> bool {
    const REDACTED_SUFFIXES: &[&str] = &[
        "KEY",
        "TOKEN",
        "PASSWORD",
        "SECRET",
        "PASS",
        "CREDENTIALS",
        "LICENSE",
    ];
    REDACTED_SUFFIXES
        .iter()
        .any(|suffix| env_var_name.ends_with(suffix))
}

pub fn is_valid_environment_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|character| character != '=' && !character.is_control())
}

/// Redact a string which could include a command with environment variables
pub fn redact_command(command: &str) -> String {
    REDACT_REGEX
        .replace_all(command, |caps: &regex::Captures| {
            let var_name = &caps[1];
            let value = &caps[2];
            if should_redact(var_name) {
                format!(r#"{}="[REDACTED]""#, var_name)
            } else {
                format!("{}={}", var_name, value)
            }
        })
        .to_string()
}

/// Describe a command for error messages and logs: program, args and working
/// directory only. Zenith: never print the environment, `Debug` of a command
/// includes every variable (API keys, tokens) and ends up in a user-visible buffer.
pub fn command_summary<A: AsRef<std::ffi::OsStr>>(
    program: &std::ffi::OsStr,
    args: impl IntoIterator<Item = A>,
    current_dir: Option<&std::path::Path>,
) -> String {
    let args: Vec<_> = args.into_iter().collect();
    // NAME=value args (`-e NAME=..`, `env NAME=.. prog`) are masked like `redact_command`; `--flag value` is not caught.
    let args: Vec<_> = args
        .iter()
        .map(|arg| redact_command(&arg.as_ref().to_string_lossy()))
        .collect();
    format!("Command {{ program: {program:?}, args: {args:?}, current_dir: {current_dir:?} }}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_redact_string_with_multiple_env_vars() {
        let input = r#"failed to spawn command cd "/code/something" && ANTHROPIC_API_KEY="sk-ant-api03-WOOOO" COMMAND_MODE="unix2003" GEMINI_API_KEY="AIGEMINIFACE" HOME="/Users/foo""#;
        let result = redact_command(input);
        let expected = r#"failed to spawn command cd "/code/something" && ANTHROPIC_API_KEY="[REDACTED]" COMMAND_MODE="unix2003" GEMINI_API_KEY="[REDACTED]" HOME="/Users/foo""#;
        assert_eq!(result, expected);
    }

    // Zenith: a spawn failure is shown to the user and logged; it must never contain the environment.
    #[test]
    fn test_command_debug_never_prints_environment() {
        let mut command = crate::command::new_command("/nonexistent/phpantom_lsp");
        command
            .arg("--stdio")
            .current_dir("/tmp")
            .env("ZENITH_TEST_SECRET", "not-a-real-secret")
            .env("API_KEY", "not-a-real-key")
            .env("PLAIN_VAR", "not-a-real-value");
        let text = format!("{command:?}");
        assert!(text.contains("/nonexistent/phpantom_lsp"), "{text}");
        assert!(text.contains("--stdio"), "{text}");
        for leaked in [
            "not-a-real",
            "ZENITH_TEST_SECRET",
            "API_KEY",
            "PLAIN_VAR",
            "envs",
        ] {
            assert!(!text.contains(leaked), "{text}");
        }
    }

    #[test]
    fn test_command_debug_redacts_secret_looking_args() {
        let mut command = crate::command::new_command("env");
        command
            .arg("FOO_TOKEN=not-a-real-token")
            .arg("-e")
            .arg("API_KEY=not-a-real-key")
            .arg("php");
        let text = format!("{command:?}");
        assert!(text.contains("FOO_TOKEN"), "{text}");
        assert!(text.contains("php"), "{text}");
        assert!(!text.contains("not-a-real"), "{text}");
    }

    #[cfg(unix)]
    #[test]
    fn test_child_spawn_error_never_prints_environment() {
        use std::process::Stdio;
        let mut command = std::process::Command::new("/nonexistent/phpantom_lsp");
        command
            .env("ZENITH_TEST_SECRET", "not-a-real-secret")
            .env("AWS_ACCESS_KEY_ID", "not-a-real-id")
            .env("DATABASE_URL", "not-a-real-url");
        let error =
            crate::process::Child::spawn(command, Stdio::null(), Stdio::null(), Stdio::null())
                .err()
                .map(|error| format!("{error:#}"))
                .unwrap_or_default();
        assert!(error.contains("/nonexistent/phpantom_lsp"), "{error}");
        for leaked in [
            "not-a-real",
            "ZENITH_TEST_SECRET",
            "AWS_ACCESS_KEY_ID",
            "DATABASE_URL",
        ] {
            assert!(!error.contains(leaked), "{error}");
        }
    }
}
