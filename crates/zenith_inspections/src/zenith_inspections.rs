//! Inspections (plan 21, milestone 1): PHPCS and PHPStan run on the saved PHP
//! file and their findings appear as ordinary diagnostics, so the gutter, inline
//! diagnostics and the project diagnostics view show them with no language server.

use anyhow::{Context as _, Result};
use futures::FutureExt as _;
use gpui::{App, AppContext as _, Entity};
use language::{Buffer, BufferEvent, DiagnosticSourceKind};
use lsp::{DiagnosticSeverity, LanguageServerId, NumberOrString};
use project::{
    Project, ProjectPath, WorktreeId,
    buffer_store::BufferStoreEvent,
    trusted_worktrees::{PathTrust, TrustedWorktrees, TrustedWorktreesEvent},
};
use serde::Deserialize;
use settings::{RegisterSetting, Settings, SettingsContent};
use std::{
    collections::{BTreeMap, HashSet},
    ffi::OsString,
    path::{Path, PathBuf},
};
use ui::{Color, IconName};
use util::ResultExt as _;
use workspace::Workspace;
use zenith_php_tools::{ProjectKind, Tool};

mod fix;
mod new_since_branch;
mod phpcbf_action;
mod run_state;
pub mod since_branch;
mod suppress;
mod tool_process;
pub use fix::{fix_files, undo_last_fix};
pub use phpcbf_action::PhpcbfProvider;
pub use run_state::{Base, Failure, InspectionRun, Job, Phase, Scope, available, run_state};
pub use suppress::{SuppressProvider, suppression_edit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// One finding. `line` and `column` are 1-based, as the tools print them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub path: PathBuf,
    pub line: u32,
    pub column: u32,
    /// Exclusive 1-based UTF-16 end of the token at `column`, when known (PHPCS only).
    pub end_column: Option<u32>,
    pub severity: Severity,
    pub message: String,
    pub rule: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Analyzer {
    Phpcs,
    Phpstan,
}

impl Analyzer {
    pub fn name(self) -> &'static str {
        match self {
            Analyzer::Phpcs => "phpcs",
            Analyzer::Phpstan => "phpstan",
        }
    }

    fn tool(self) -> Tool {
        match self {
            Analyzer::Phpcs => Tool::Phpcs,
            Analyzer::Phpstan => Tool::Phpstan,
        }
    }

    /// Ids no language server gets (they count up from 0), so each analyzer's
    /// diagnostics replace only its own.
    pub fn server_id(self) -> LanguageServerId {
        match self {
            Analyzer::Phpcs => LanguageServerId(usize::MAX - 1),
            Analyzer::Phpstan => LanguageServerId(usize::MAX - 2),
        }
    }

    pub fn parse(self, output: &str) -> Result<Vec<Problem>> {
        match self {
            Analyzer::Phpcs => parse_phpcs(output),
            Analyzer::Phpstan => parse_phpstan(output),
        }
    }

    /// Arguments after the tool, or `None` when it should not run here.
    pub fn args(self, root: &Path, kind: ProjectKind, file: &Path) -> Option<Vec<OsString>> {
        let mut args: Vec<OsString> = match self {
            Analyzer::Phpcs => {
                // No cache: a ruleset may put it in the project, where the tool can't write.
                let mut args = vec![
                    "-q".into(),
                    "--report=json".into(),
                    "--no-colors".into(),
                    "--no-cache".into(),
                    // A ruleset's basepath would shorten the paths in the report.
                    "--basepath=".into(),
                ];
                args.push(phpcs_standard(root, kind));
                args
            }
            // Without the project's config PHPStan reports every WordPress or
            // framework function as unknown, so it only runs where one exists.
            Analyzer::Phpstan => {
                find_config(root, PHPSTAN_CONFIGS)?;
                vec![
                    "analyse".into(),
                    "--error-format=json".into(),
                    "--no-progress".into(),
                    "--no-interaction".into(),
                    // Analyses in this one process: PHPStan's workers need a local
                    // server, and the sandbox has no network.
                    "--debug".into(),
                ]
            }
        };
        args.push(file.into());
        Some(args)
    }
}

/// Always given, so PHPCS never goes looking for a ruleset itself (it climbs
/// from the working folder into its parents, outside the trusted root): the
/// root's own ruleset, else the standard for the project's kind. The ruleset goes
/// by file name, relative to the working folder (the root): PHPCS splits
/// `--standard` at commas, so a root named `acme,inc` would break an absolute path.
fn phpcs_standard(root: &Path, kind: ProjectKind) -> OsString {
    let mut arg = OsString::from("--standard=");
    match find_phpcs_ruleset(root) {
        Some(ruleset) => arg.push(ruleset.file_name().unwrap_or(ruleset.as_os_str())),
        None => arg.push(match kind {
            ProjectKind::WordPress => "WordPress",
            ProjectKind::Laravel | ProjectKind::Php => "PSR12",
        }),
    }
    arg
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixOutcome {
    /// Nothing PHPCBF could fix.
    Nothing,
    Fixed,
    /// Fixed what it could; some findings need a hand.
    FixedSome,
}

/// PHPCBF exits 0 with nothing to fix, 1 when it fixed all, 2 when some remain.
pub fn fix_outcome(code: Option<i32>) -> Result<FixOutcome> {
    match code {
        Some(0) => Ok(FixOutcome::Nothing),
        Some(1) => Ok(FixOutcome::Fixed),
        Some(2) => Ok(FixOutcome::FixedSome),
        other => anyhow::bail!("exit code {other:?}"),
    }
}

/// Fixes `file` in place with PHPCBF; `None` when there is no phpcbf to run. For the
/// tests of the launch and the sandbox only: the app fixes a copy (`fix_files`).
#[cfg(test)]
pub async fn run_fix(
    root: &Path,
    file: &Path,
    php: &Path,
    managed_bin: Option<&Path>,
    path_dirs: &[PathBuf],
) -> Option<Result<FixOutcome>> {
    let (program, args) = phpcbf_command(root, file, php, managed_bin, path_dirs)?;
    let output = tool_process::output(&program, args, root, Some(file))
        .await
        .context("running phpcbf");
    Some(output.and_then(|output| {
        fix_outcome(output.status.code()).with_context(|| failure_text(&output))
    }))
}

/// PHPCBF and its arguments to fix `file`, run in `root`; `None` when there is none.
fn phpcbf_command(
    root: &Path,
    file: &Path,
    php: &Path,
    managed_bin: Option<&Path>,
    path_dirs: &[PathBuf],
) -> Option<(PathBuf, Vec<OsString>)> {
    let kind = zenith_php_tools::detect_project(root);
    let tool = zenith_php_tools::resolve(root, Tool::Phpcbf, managed_bin, path_dirs)?;
    let (program, mut args) = launch(php, &tool.path);
    args.extend(["-q".into(), "--no-colors".into()]);
    args.push(phpcs_standard(root, kind));
    args.push(file.into());
    Some((program, args))
}

/// The standard PHPCS checks `root` against, as the panel names it: the project's
/// ruleset file, else WordPress or PSR-12. Reads the disk.
pub fn phpcs_label(root: &Path) -> String {
    if let Some(name) = find_phpcs_ruleset(root)
        .as_deref()
        .and_then(Path::file_name)
    {
        return name.to_string_lossy().into_owned();
    }
    match zenith_php_tools::detect_project(root) {
        ProjectKind::WordPress => "WordPress".into(),
        ProjectKind::Laravel | ProjectKind::Php => "PSR-12".into(),
    }
}

/// Zenith's own tools for the project at `root`.
fn profile_bin(root: &Path) -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| {
        let kind = zenith_php_tools::detect_project(root);
        zenith_php_tools::managed_bin(
            Path::new(&home),
            zenith_php_tools::Profile::for_project(kind),
        )
    })
}

/// What a failed tool said. PHPCS and PHPStan's `--debug` print their own errors to stdout,
/// PHP its warnings to stderr.
fn failure_text(output: &std::process::Output) -> String {
    const MAX_CHARS: usize = 1000;
    [&output.stderr, &output.stdout]
        .map(|text| {
            let text = String::from_utf8_lossy(text);
            text.trim().chars().take(MAX_CHARS).collect::<String>()
        })
        .join("\n")
        .trim()
        .to_string()
}

const PHPCS_CONFIGS: &[&str] = &[
    ".phpcs.xml",
    "phpcs.xml",
    ".phpcs.xml.dist",
    "phpcs.xml.dist",
];
/// In PHPStan's own order.
const PHPSTAN_CONFIGS: &[&str] = &[
    ".phpstan.neon",
    "phpstan.neon",
    ".phpstan.neon.dist",
    "phpstan.neon.dist",
    ".phpstan.dist.neon",
    "phpstan.dist.neon",
];

fn find_config(root: &Path, names: &[&str]) -> Option<PathBuf> {
    names
        .iter()
        .map(|name| root.join(name))
        .find(|path| path.is_file())
}

/// The ruleset in the worktree root, in PHPCS's own order. Parents are not
/// searched: a ruleset can load PHP code, and a parent is not the trusted root.
fn find_phpcs_ruleset(root: &Path) -> Option<PathBuf> {
    find_config(root, PHPCS_CONFIGS)
}

/// PHP prints deprecation notices and PHPStan its config note to stdout ahead of
/// the report; the report is the first line that opens a JSON object.
fn json_part(output: &str) -> &str {
    if output.starts_with('{') {
        return output;
    }
    output
        .find("\n{")
        .map_or(output, |start| &output[start + 1..])
}

#[derive(Deserialize)]
struct PhpcsReport {
    files: BTreeMap<PathBuf, PhpcsFile>,
}

#[derive(Deserialize)]
struct PhpcsFile {
    messages: Vec<PhpcsMessage>,
}

#[derive(Deserialize)]
struct PhpcsMessage {
    message: String,
    source: Option<String>,
    #[serde(rename = "type")]
    kind: String,
    line: u32,
    column: u32,
    #[serde(default)]
    fixable: bool,
}

/// A finding's line, rule and message, which mapping its columns leaves as they are.
pub type FindingKey = (u32, Option<String>, String);

/// The findings of a `phpcs --report=json` that PHPCBF says it can fix.
pub fn phpcs_fixable(output: &str) -> HashSet<FindingKey> {
    serde_json::from_str::<PhpcsReport>(json_part(output))
        .context("phpcs output")
        .log_err()
        .into_iter()
        .flat_map(|report| report.files.into_values())
        .flat_map(|file| file.messages)
        .filter(|message| message.fixable)
        .map(|message| (message.line, message.source, message.message))
        .collect()
}

/// The key of a fixable finding in a diagnostic's `data`.
const FIXABLE: &str = "zenith_phpcbf";

/// Whether PHPCS said that PHPCBF can fix the finding. It only offers the fix: a
/// language server can set the same data, and the fix repeats every check.
pub fn is_fixable(diagnostic: &language::Diagnostic) -> bool {
    diagnostic.data.as_ref().and_then(|data| data.get(FIXABLE))
        == Some(&serde_json::Value::Bool(true))
}

/// `phpcs --report=json`.
pub fn parse_phpcs(output: &str) -> Result<Vec<Problem>> {
    let report: PhpcsReport = serde_json::from_str(json_part(output)).context("phpcs output")?;
    Ok(report
        .files
        .into_iter()
        .flat_map(|(path, file)| {
            file.messages.into_iter().map(move |message| Problem {
                path: path.clone(),
                line: message.line,
                column: message.column,
                end_column: None,
                severity: if message.kind == "ERROR" {
                    Severity::Error
                } else {
                    Severity::Warning
                },
                message: message.message,
                rule: message.source,
            })
        })
        .collect())
}

#[derive(Deserialize)]
struct PhpstanReport {
    files: BTreeMap<String, PhpstanFile>,
}

#[derive(Deserialize)]
struct PhpstanFile {
    messages: Vec<PhpstanMessage>,
}

#[derive(Deserialize)]
struct PhpstanMessage {
    message: String,
    line: Option<u32>,
    identifier: Option<String>,
    tip: Option<String>,
}

/// `phpstan analyse --error-format=json`. An empty `files` is a JSON array.
pub fn parse_phpstan(output: &str) -> Result<Vec<Problem>> {
    let json: serde_json::Value =
        serde_json::from_str(json_part(output)).context("phpstan output")?;
    // Top-level errors are config or bootstrap failures, or notes such as an
    // unmatched ignore pattern. With findings beside them, keep the findings.
    let top_level: Vec<String> = json
        .get("errors")
        .and_then(|errors| errors.as_array())
        .into_iter()
        .flatten()
        .map(|error| match error.as_str() {
            Some(text) => text.to_string(),
            None => error.to_string(),
        })
        .collect();
    let problems = if json.get("files").is_some_and(|files| files.is_array()) {
        Vec::new()
    } else {
        phpstan_files(serde_json::from_value(json).context("phpstan output")?)
    };
    if problems.is_empty() && !top_level.is_empty() {
        anyhow::bail!("{}", top_level.join("; "));
    }
    for error in &top_level {
        log::warn!("phpstan: {error}");
    }
    Ok(problems)
}

/// PHPStan's identifier for "Ignored error pattern ... was not matched".
const IGNORE_UNMATCHED: &str = "ignore.unmatched";

fn phpstan_files(report: PhpstanReport) -> Vec<Problem> {
    report
        .files
        .into_iter()
        .flat_map(|(path, file)| {
            // Trait errors arrive as "/x/T.php (in context of class C)".
            let path = PathBuf::from(path.split(" (in context of").next().unwrap_or(&path));
            // A stale baseline entry is housekeeping, not a problem in the code
            // (whole-project runs report it as a line-less file message).
            let messages = file
                .messages
                .into_iter()
                .filter(|message| message.identifier.as_deref() != Some(IGNORE_UNMATCHED));
            messages.map(move |message| Problem {
                path: path.clone(),
                line: message.line.unwrap_or(1),
                column: 1,
                end_column: None,
                severity: Severity::Error,
                message: match message.tip {
                    Some(tip) => format!("{}\n{tip}", message.message),
                    None => message.message,
                },
                rule: message.identifier,
            })
        })
        .collect()
}

/// PHPCS counts a tab as up to `tab_width` columns; the editor counts characters.
/// Returns the editor's UTF-16 column, so characters outside the BMP count twice.
pub fn char_column(line: &str, column: u32, tab_width: u32) -> u32 {
    let mut expanded = 1;
    let mut utf16 = 1;
    for character in line.chars() {
        if expanded >= column {
            break;
        }
        expanded += if character == '\t' {
            tab_width - (expanded - 1) % tab_width
        } else {
            1
        };
        utf16 += character.len_utf16() as u32;
    }
    utf16
}

/// Where the token at the 1-based UTF-16 `column` of `line` ends (exclusive, same
/// units), so an underline can cover all of it. A token is a word (letters, digits,
/// `_`, `$`), a run of spaces and tabs, or any other single character. `None` when
/// the column is not on a character of the line. One pass, never re-scanning.
pub fn token_end(line: &str, column: u32) -> Option<u32> {
    #[derive(PartialEq)]
    enum Class {
        Word,
        Blank,
        Other,
    }
    let class = |character: char| {
        if character.is_alphanumeric() || character == '_' || character == '$' {
            Class::Word
        } else if character == ' ' || character == '\t' {
            Class::Blank
        } else {
            Class::Other
        }
    };
    if column == 0 {
        return None;
    }
    let mut position = 1u32;
    let mut token: Option<Class> = None;
    for character in line.chars() {
        let width = character.len_utf16() as u32;
        match &token {
            None if position + width > column => {
                let first = class(character);
                if first == Class::Other {
                    return Some(position + width);
                }
                token = Some(first);
            }
            Some(first) if class(character) != *first => return Some(position),
            _ => {}
        }
        position += width;
    }
    token.map(|_| position)
}

/// A ruleset is small; a bigger one (or a device) is not read.
const RULESET_MAX: u64 = 1024 * 1024;
/// The most of a PHP file read to map tab columns; a bigger one keeps PHPCS's columns.
const PHP_FILE_MAX: u64 = 16 * 1024 * 1024;

/// The project ruleset's `<arg name="tab-width" value="N"/>`, else PHPCS's default.
pub fn ruleset_tab_width(root: &Path) -> u32 {
    find_phpcs_ruleset(root)
        .and_then(|ruleset| zenith_php_tools::read_regular(&ruleset, RULESET_MAX))
        .and_then(|xml| tab_width_in(&String::from_utf8_lossy(&xml)))
        .unwrap_or(PHPCS_TAB_WIDTH)
}

fn tab_width_in(xml: &str) -> Option<u32> {
    let after = &xml[xml.find("name=\"tab-width\"")?..];
    let tag = &after[..after.find('>')?];
    let value = &tag[tag.find("value=\"")? + 7..];
    value[..value.find('"')?]
        .parse()
        .ok()
        .filter(|width| *width > 0)
}

fn fix_tab_columns(problems: &mut [Problem], text: &str, tab_width: u32) {
    let lines: Vec<&str> = text.lines().collect();
    for problem in problems {
        if let Some(line) = lines.get(problem.line.saturating_sub(1) as usize) {
            problem.column = char_column(line, problem.column, tab_width);
            problem.end_column = token_end(line, problem.column);
        }
    }
}

/// PHPCS's default, and the WordPress ruleset's.
const PHPCS_TAB_WIDTH: u32 = 4;

/// Problems as an LSP publish for `path`. `update_diagnostic_entries` would be
/// simpler but only exists in test builds; this is the path real servers take,
/// and it numbers the diagnostic groups from Zed's own counter.
pub fn publish_params(
    analyzer: Analyzer,
    path: &Path,
    problems: &[Problem],
) -> Option<lsp::PublishDiagnosticsParams> {
    publish_findings(analyzer, path, problems, &HashSet::new())
}

/// [`publish_params`], marking the findings in `fixable`.
fn publish_findings(
    analyzer: Analyzer,
    path: &Path,
    problems: &[Problem],
    fixable: &HashSet<FindingKey>,
) -> Option<lsp::PublishDiagnosticsParams> {
    let uri = lsp::Uri::from_file_path(path).ok()?;
    let diagnostics = problems
        .iter()
        .map(|problem| {
            let line = problem.line.saturating_sub(1);
            let start = lsp::Position::new(line, problem.column.saturating_sub(1));
            // Cover the whole token when the end is known; else zero-width, which
            // upstream widens to one character.
            let end = match problem.end_column {
                Some(end) if end > problem.column => lsp::Position::new(line, end - 1),
                _ => start,
            };
            lsp::Diagnostic {
                range: lsp::Range::new(start, end),
                severity: Some(match problem.severity {
                    Severity::Error => DiagnosticSeverity::ERROR,
                    Severity::Warning => DiagnosticSeverity::WARNING,
                }),
                code: problem.rule.clone().map(NumberOrString::String),
                source: Some(analyzer.name().to_string()),
                message: lsp::DiagnosticMessage::String(problem.message.clone()),
                data: fixable
                    .contains(&(problem.line, problem.rule.clone(), problem.message.clone()))
                    .then(|| serde_json::json!({ FIXABLE: true })),
                ..lsp::Diagnostic::default()
            }
        })
        .collect();
    Some(lsp::PublishDiagnosticsParams {
        uri,
        diagnostics,
        version: None,
    })
}

/// Replaces `analyzer`'s diagnostics for `path`. Disk-based, so they follow
/// edits made after the save.
pub fn push_diagnostics(
    lsp_store: &mut project::LspStore,
    analyzer: Analyzer,
    path: &Path,
    problems: &[Problem],
    cx: &mut gpui::Context<project::LspStore>,
) -> Result<()> {
    push_findings(lsp_store, analyzer, path, problems, &HashSet::new(), cx)
}

/// [`push_diagnostics`], marking the findings in `fixable`.
fn push_findings(
    lsp_store: &mut project::LspStore,
    analyzer: Analyzer,
    path: &Path,
    problems: &[Problem],
    fixable: &HashSet<FindingKey>,
    cx: &mut gpui::Context<project::LspStore>,
) -> Result<()> {
    let params = publish_findings(analyzer, path, problems, fixable).context("diagnostic path")?;
    let sources = [analyzer.name().to_string()];
    lsp_store.merge_lsp_diagnostics(
        DiagnosticSourceKind::Other,
        vec![project::lsp_store::DocumentDiagnosticsUpdate {
            diagnostics: params,
            result_id: None,
            registration_id: None,
            server_id: analyzer.server_id(),
            disk_based_sources: std::borrow::Cow::Borrowed(&sources),
        }],
        |_, _, _| false,
        cx,
    )
}

/// `vendor/bin` tools are PHP scripts: run them with the PHP Zenith found, since
/// an app started from the Dock may not have it on `PATH`.
pub fn launch(php: &Path, tool: &Path) -> (PathBuf, Vec<OsString>) {
    // A .phar can be tens of megabytes; the first line is all that matters.
    let mut head = Vec::new();
    std::fs::File::open(tool)
        .and_then(|file| std::io::Read::read_to_end(&mut std::io::Read::take(file, 256), &mut head))
        .log_err();
    let end = head
        .iter()
        .position(|byte| *byte == b'\n')
        .unwrap_or(head.len());
    let first_line = String::from_utf8_lossy(&head[..end]);
    if (first_line.starts_with("#!") && first_line.contains("php"))
        || first_line.starts_with("<?php")
    {
        // OPcache makes a lock file in /tmp, where the sandbox stops it.
        let args = vec!["-d".into(), "opcache.enable_cli=0".into(), tool.into()];
        (php.to_path_buf(), args)
    } else {
        (tool.to_path_buf(), Vec::new())
    }
}

/// Runs the analyzer on `file`; `None` when it has no tool or should not run.
pub async fn run(
    analyzer: Analyzer,
    root: &Path,
    file: &Path,
    php: &Path,
    managed_bin: Option<&Path>,
    path_dirs: &[PathBuf],
) -> Option<Result<Vec<Problem>>> {
    let found = run_findings(analyzer, root, file, php, managed_bin, path_dirs).await?;
    Some(found.map(|(problems, _)| problems))
}

/// What a tool that ran and failed said, with its exit code.
#[derive(Debug)]
struct ExitFailure {
    code: Option<i32>,
    text: String,
}

impl std::fmt::Display for ExitFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.text)
    }
}

fn failure_of(error: &anyhow::Error) -> Failure {
    match error.downcast_ref::<ExitFailure>() {
        Some(failure) => Failure {
            code: failure.code,
            text: failure.text.clone(),
        },
        None => Failure {
            code: None,
            text: format!("{error:#}"),
        },
    }
}

/// [`run`], with the findings PHPCBF can fix.
async fn run_findings(
    analyzer: Analyzer,
    root: &Path,
    file: &Path,
    php: &Path,
    managed_bin: Option<&Path>,
    path_dirs: &[PathBuf],
) -> Option<Result<(Vec<Problem>, HashSet<FindingKey>)>> {
    let kind = zenith_php_tools::detect_project(root);
    let args = analyzer.args(root, kind, file)?;
    let tool = zenith_php_tools::resolve(root, analyzer.tool(), managed_bin, path_dirs)?;
    let (program, mut full_args) = launch(php, &tool.path);
    full_args.extend(args);
    if analyzer == Analyzer::Phpstan {
        match tool_process::phpstan_config(root, &find_config(root, PHPSTAN_CONFIGS)?) {
            Ok(config) => full_args.extend(["--configuration".into(), config.into()]),
            Err(error) => return Some(Err(error.context("writing the phpstan config"))),
        }
    }
    let result = tool_process::output(&program, full_args, root, None)
        .await
        .with_context(|| format!("running {}", analyzer.name()));
    Some(result.and_then(|output| {
        // Both tools exit non-zero when they find something; the JSON says what.
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut problems = analyzer.parse(&stdout).with_context(|| ExitFailure {
            code: output.status.code(),
            text: failure_text(&output),
        })?;
        if analyzer == Analyzer::Phpcs
            && let Some(text) = zenith_php_tools::read_regular(file, PHP_FILE_MAX + 1)
                .filter(|bytes| bytes.len() as u64 <= PHP_FILE_MAX)
                .and_then(|bytes| String::from_utf8(bytes).ok())
        {
            fix_tab_columns(&mut problems, &text, ruleset_tab_width(root));
        }
        let fixable = match analyzer {
            Analyzer::Phpcs => phpcs_fixable(&stdout),
            Analyzer::Phpstan => HashSet::new(),
        };
        Ok((problems, fixable))
    }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, RegisterSetting)]
pub struct InspectionSettings {
    /// Read once at init, so a change takes effect after a restart.
    pub enabled: bool,
    pub phpcs: bool,
    pub phpstan: bool,
    pub run_on_save: bool,
    pub max_parallel: usize,
}

impl Settings for InspectionSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let inspections = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.inspections.as_ref());
        let flag = |value: Option<bool>| value.unwrap_or(true);
        Self {
            enabled: flag(inspections.and_then(|settings| settings.enabled)),
            phpcs: flag(inspections.and_then(|settings| settings.phpcs)),
            phpstan: flag(inspections.and_then(|settings| settings.phpstan)),
            run_on_save: flag(inspections.and_then(|settings| settings.run_on_save)),
            max_parallel: inspections
                .and_then(|settings| settings.max_parallel)
                .map_or(2, |count| count.max(1) as usize),
        }
    }
}

impl InspectionSettings {
    pub fn analyzers(&self) -> Vec<Analyzer> {
        [
            (Analyzer::Phpcs, self.phpcs),
            (Analyzer::Phpstan, self.phpstan),
        ]
        .into_iter()
        .filter_map(|(analyzer, enabled)| enabled.then_some(analyzer))
        .collect()
    }
}

gpui::actions!(
    zenith_inspections,
    [
        /// Runs PHPCS and PHPStan on every PHP file git reports as changed.
        InspectChangedFiles,
        /// Fixes the formatting problems in the current PHP file with PHPCBF.
        FixFileWithPhpcbf,
        /// Runs PHPCS and PHPStan on the current PHP file now (PhpStorm's
        /// Inspect Code on a file), whatever `run_on_save` says.
        InspectCurrentFile,
        /// Runs PHPCS and PHPStan on every PHP file in the project's trusted folders.
        InspectProject,
        /// Switches this project between all PHPCS/PHPStan findings and only those
        /// on lines changed since the default branch.
        ToggleNewSinceBranch,
        /// Ends the running inspection or fix.
        StopInspection,
        /// Puts back what the last PHPCBF fix changed, in files not edited since.
        UndoLastFix
    ]
);

/// PHP files in `git status --porcelain=v1 -z` output that still exist.
pub fn changed_php_files(root: &Path, status: &str) -> Vec<PathBuf> {
    let mut entries = status.split('\0').filter(|entry| !entry.is_empty());
    let mut files = Vec::new();
    while let Some(entry) = entries.next() {
        let (Some(code), Some(path)) = (entry.get(..2), entry.get(3..)) else {
            continue;
        };
        // A rename lists its old path as a second entry.
        if code.contains('R') || code.contains('C') {
            entries.next();
        }
        if code.contains('D') || !path.ends_with(".php") {
            continue;
        }
        files.push(root.join(path));
    }
    files
}

/// Runs at most `limit` jobs at once, starting the next as each one finishes, and
/// hands each result to `each` as it comes.
async fn run_limited_each<Start, Fut, Output>(
    jobs: Vec<Start>,
    limit: usize,
    mut each: impl FnMut(Output),
) where
    Start: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Output>,
{
    use futures::StreamExt as _;
    let mut outputs = std::pin::pin!(
        futures::stream::iter(jobs.into_iter().map(|job| job())).buffer_unordered(limit.max(1))
    );
    while let Some(output) = outputs.next().await {
        each(output);
    }
}

#[cfg(test)]
async fn run_limited<Start, Fut, Output>(jobs: Vec<Start>, limit: usize) -> Vec<Output>
where
    Start: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Output>,
{
    let mut outputs = Vec::new();
    run_limited_each(jobs, limit, |output| outputs.push(output)).await;
    outputs
}

/// Git's toplevel and porcelain status for a folder, or a message why not.
async fn git_changes(root: &Path) -> Result<(PathBuf, String), String> {
    let git = |args: &'static [&'static str]| {
        let root = root.to_path_buf();
        async move {
            since_branch::git_command(&root)
                .args(args)
                .kill_on_drop(true)
                .output()
                .await
        }
    };
    let toplevel = match git(&["rev-parse", "--show-toplevel"]).await {
        Ok(output) if output.status.success() => {
            PathBuf::from(String::from_utf8_lossy(&output.stdout).trim())
        }
        Ok(_) => return Err("This folder is not a git repository.".into()),
        Err(error) => return Err(format!("Could not run git: {error}")),
    };
    match git(&[
        "status",
        "--porcelain=v1",
        "-z",
        "--untracked-files=all",
        "--ignore-submodules=all",
    ])
    .await
    {
        Ok(output) if output.status.success() => Ok((
            toplevel,
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )),
        Ok(output) => Err(since_branch::capped(&output.stderr)),
        Err(error) => Err(format!("Could not run git: {error}")),
    }
}

/// Changed PHP files inside `root`; git reports them from the repository's top.
pub fn changed_php_files_in(root: &Path, toplevel: &Path, status: &str) -> Vec<PathBuf> {
    // Git prints the resolved toplevel; compare in the same form.
    let real_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let toplevel = std::fs::canonicalize(toplevel).unwrap_or_else(|_| toplevel.to_path_buf());
    changed_php_files(&toplevel, status)
        .into_iter()
        .filter_map(|path| {
            let relative = path.strip_prefix(&real_root).ok()?;
            Some(root.join(relative))
        })
        .collect()
}

/// Where the tools run: the worktree root, or its folder when a file was opened
/// on its own (the worktree root is then the file itself).
pub fn working_folder(root: &Path, single_file: bool) -> PathBuf {
    match root.parent() {
        Some(parent) if single_file => parent.to_path_buf(),
        _ => root.to_path_buf(),
    }
}

fn worktree_folder(worktree: &Entity<project::Worktree>, cx: &App) -> PathBuf {
    let worktree = worktree.read(cx);
    working_folder(&worktree.abs_path(), worktree.is_single_file())
}

fn inspect_changed_files(
    workspace: &mut Workspace,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    let project = workspace.project().clone();
    if !project.read(cx).is_local() {
        return notify(
            workspace,
            "PHP tools run on local projects only.".into(),
            Color::Accent,
            cx,
        );
    }
    let worktrees: Vec<(WorktreeId, PathBuf)> = project
        .read(cx)
        .visible_worktrees(cx)
        .filter(|worktree| !worktree.read(cx).is_single_file())
        .map(|worktree| {
            (
                worktree.read(cx).id(),
                worktree.read(cx).abs_path().to_path_buf(),
            )
        })
        .collect();
    let trusted: Vec<(WorktreeId, PathBuf)> = worktrees
        .iter()
        .filter(|(id, _)| zenith_php_tools::worktree_trusted(&project, *id, cx))
        .cloned()
        .collect();
    if trusted.is_empty() {
        let (message, color) = if worktrees.is_empty() {
            ("Open a folder first.", Color::Accent)
        } else {
            ("Trust this project to run its PHP tools.", Color::Warning)
        };
        return notify(workspace, message.into(), color, cx);
    }
    let Some(state) =
        run_state::start(&project, Some(Scope::ChangedFiles), Job::Inspect, false, cx)
    else {
        return refuse_busy(workspace, cx);
    };
    // Trusted folders only; `base_branch` checks trust again before any git.
    let trusted: Vec<_> = trusted
        .into_iter()
        .map(|(id, root)| {
            let base = since_base_for(&project, id, cx);
            (id, root, base)
        })
        .collect();
    let max_parallel = InspectionSettings::get_global(cx).max_parallel;
    let run = state.clone();
    let task = cx.spawn_in(window, async move |workspace, cx| {
        let mut files = Vec::new();
        let mut problems = Vec::new();
        let mut branch_note = None;
        let mut bases = std::collections::HashMap::new();
        for (worktree_id, root, base) in trusted {
            if let Some(base) = base {
                bases.insert(worktree_id, base.clone());
                let branch_files = match base.await {
                    Ok(base) => {
                        cx.background_spawn({
                            let root = root.clone();
                            async move { since_branch::branch_php_files(&root, &base).await }
                        })
                        .await
                    }
                    Err(message) => Err(message),
                };
                match branch_files {
                    Ok(branch_files) => {
                        files.extend(branch_files.into_iter().map(|file| (worktree_id, file)))
                    }
                    Err(message) => {
                        branch_note = Some(new_since_branch::listing_fallback_message(&message))
                    }
                }
            }
            let changes = cx
                .background_spawn({
                    let root = root.clone();
                    async move { git_changes(&root).await }
                })
                .await;
            match changes {
                Ok((toplevel, status)) => files.extend(
                    changed_php_files_in(&root, &toplevel, &status)
                        .into_iter()
                        .map(|file| (worktree_id, file)),
                ),
                Err(message) => problems.push(message),
            }
        }
        let mut seen = std::collections::HashSet::new();
        files.retain(|file| seen.insert(file.clone()));
        let message = changed_files_message(files.len(), problems.first(), branch_note);
        inspect_files(
            project,
            files,
            Some(message),
            max_parallel,
            bases,
            run,
            workspace,
            cx,
        )
        .await;
    });
    run_state::set_task(&state, task, cx);
}

fn refuse_busy(workspace: &mut Workspace, cx: &mut gpui::Context<Workspace>) {
    notify(workspace, run_state::BUSY.into(), Color::Warning, cx);
}

/// The notice that starts "inspect changed files". A failed branch listing is
/// added only when there is nothing to inspect: otherwise each run reports it.
fn changed_files_message(
    count: usize,
    problem: Option<&String>,
    branch_note: Option<String>,
) -> String {
    let message = match (count, problem) {
        (0, Some(problem)) => problem.clone(),
        (0, None) => "No changed PHP files.".to_string(),
        (1, _) => "Inspecting 1 changed PHP file.".to_string(),
        (count, _) => format!("Inspecting {count} changed PHP files."),
    };
    match (count, branch_note) {
        (0, Some(note)) => format!("{message} {note}"),
        _ => message,
    }
}

/// Inspects `files` at most `max_parallel` at a time, keeping `state` up to date.
/// With a `message`, announces the run and shows any tool failures at its end; without
/// one, the run's state is all that tells them.
async fn inspect_files(
    project: Entity<Project>,
    files: Vec<(WorktreeId, PathBuf)>,
    message: Option<String>,
    max_parallel: usize,
    mut bases: std::collections::HashMap<WorktreeId, new_since_branch::SharedBase>,
    state: Entity<InspectionRun>,
    workspace: gpui::WeakEntity<Workspace>,
    cx: &mut gpui::AsyncWindowContext,
) {
    let quiet = message.is_none();
    if let Some(message) = message {
        workspace
            .update(cx, |workspace, cx| {
                notify(workspace, message, Color::Accent, cx)
            })
            .log_err();
    }
    state.update(cx, |state, cx| state.begin(files.clone(), cx));
    // One base lookup per folder for the whole batch, not one per file.
    let folders: std::collections::HashSet<WorktreeId> = files.iter().map(|(id, _)| *id).collect();
    for worktree_id in folders {
        if bases.contains_key(&worktree_id) {
            continue;
        }
        if let Ok(Some(base)) = cx.update(|_, cx| since_base_for(&project, worktree_id, cx)) {
            bases.insert(worktree_id, base);
        }
    }
    let jobs: Vec<_> = files
        .into_iter()
        .map(|(worktree_id, file)| {
            let (project, mut cx) = (project.clone(), cx.clone());
            let base = bases.get(&worktree_id).cloned();
            move || async move {
                match cx.update(|_, cx| inspect_path_with(&project, worktree_id, file, base, cx)) {
                    Ok(task) => task.await,
                    Err(_) => Report::default(),
                }
            }
        })
        .collect();
    let mut report = Report::default();
    run_limited_each(jobs, max_parallel, |each: Report| {
        state.update(cx, |state, cx| {
            for (analyzer, failure) in each.failures {
                state.fail(analyzer, failure, cx);
            }
            state.file_done(cx);
        });
        report.errors.extend(each.errors);
        report.notes.extend(each.notes);
    })
    .await;
    state.update(cx, |state, cx| state.finish(cx));
    if quiet {
        for message in report.errors.iter().chain(&report.notes) {
            log::info!("inspections: {message}");
        }
        return;
    }
    workspace
        .update(cx, |workspace, cx| report_run(workspace, report, cx))
        .log_err();
}

/// PHP files in a folder of the project, skipping git-ignored ones (`vendor`).
pub fn folder_php_files(
    project: &Entity<Project>,
    folder: &ProjectPath,
    cx: &App,
) -> Vec<(WorktreeId, PathBuf)> {
    let Some(worktree) = project.read(cx).worktree_for_id(folder.worktree_id, cx) else {
        return Vec::new();
    };
    let worktree = worktree.read(cx);
    worktree
        .traverse_from_path(true, false, false, &folder.path)
        .take_while(|entry| entry.path.starts_with(&folder.path))
        .filter(|entry| entry.path.extension() == Some("php"))
        .map(|entry| (folder.worktree_id, worktree.absolutize(&entry.path)))
        .collect()
}

fn inspect_folder(
    workspace: &mut Workspace,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    let project = workspace.project().clone();
    let Some(folder) = workspace
        .panel::<project_panel::ProjectPanel>(cx)
        .and_then(|panel| panel.read(cx).selected_entry_project_path(cx))
    else {
        return;
    };
    if !project.read(cx).is_local() {
        return notify(
            workspace,
            "PHP tools run on local projects only.".into(),
            Color::Accent,
            cx,
        );
    }
    if !zenith_php_tools::worktree_trusted(&project, folder.worktree_id, cx) {
        return notify(
            workspace,
            "Trust this project to run its PHP tools.".into(),
            Color::Warning,
            cx,
        );
    }
    let files = folder_php_files(&project, &folder, cx);
    let message = match files.len() {
        0 => "No PHP files in this folder.".to_string(),
        1 => "Inspecting 1 PHP file.".to_string(),
        count => format!("Inspecting {count} PHP files."),
    };
    let Some(state) = run_state::start(&project, None, Job::Inspect, false, cx) else {
        return refuse_busy(workspace, cx);
    };
    let max_parallel = InspectionSettings::get_global(cx).max_parallel;
    let run = state.clone();
    let task = cx.spawn_in(window, async move |workspace, cx| {
        inspect_files(
            project,
            files,
            Some(message),
            max_parallel,
            Default::default(),
            run,
            workspace,
            cx,
        )
        .await;
    });
    run_state::set_task(&state, task, cx);
}

/// Runs `scope` for the Problems panel. The run's state tells how it goes, so there is
/// no start or failure toast.
pub fn run_scope(
    workspace: &mut Workspace,
    scope: Scope,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    if !workspace.project().read(cx).is_local() {
        return notify(
            workspace,
            "PHP tools run on local projects only.".into(),
            Color::Accent,
            cx,
        );
    }
    match scope {
        Scope::CurrentFile => inspect_current_file(workspace, true, window, cx),
        Scope::Project => inspect_project_quietly(workspace, window, cx),
        Scope::SinceBranch | Scope::ChangedFiles => inspect_git_scope(workspace, scope, window, cx),
    }
}

/// The whole project, listed off the main thread: a big tree takes longer than a frame.
fn inspect_project_quietly(
    workspace: &mut Workspace,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    let project = workspace.project().clone();
    let worktree_ids = project
        .read(cx)
        .visible_worktrees(cx)
        .map(|worktree| worktree.read(cx).id())
        .collect::<Vec<_>>();
    let mut snapshots = Vec::new();
    let mut untrusted = 0;
    for worktree_id in worktree_ids {
        if !zenith_php_tools::worktree_trusted(&project, worktree_id, cx) {
            untrusted += 1;
        } else if let Some(worktree) = project.read(cx).worktree_for_id(worktree_id, cx) {
            snapshots.push((worktree_id, worktree.read(cx).snapshot()));
        }
    }
    if snapshots.is_empty() && untrusted > 0 {
        return notify(
            workspace,
            "Trust this project to run its PHP tools.".into(),
            Color::Warning,
            cx,
        );
    }
    let Some(state) = run_state::start(&project, Some(Scope::Project), Job::Inspect, false, cx)
    else {
        return refuse_busy(workspace, cx);
    };
    let max_parallel = InspectionSettings::get_global(cx).max_parallel;
    let run = state.clone();
    let task = cx.spawn_in(window, async move |workspace, cx| {
        let files = cx
            .background_spawn(async move {
                let mut files = Vec::new();
                for (worktree_id, snapshot) in &snapshots {
                    let entries = snapshot.traverse_from_path(
                        true,
                        false,
                        false,
                        util::rel_path::RelPath::empty(),
                    );
                    files.extend(
                        entries
                            .filter(|entry| entry.path.extension() == Some("php"))
                            .map(|entry| (*worktree_id, snapshot.absolutize(&entry.path))),
                    );
                }
                files
            })
            .await;
        inspect_files(
            project,
            files,
            None,
            max_parallel,
            Default::default(),
            run,
            workspace,
            cx,
        )
        .await;
    });
    run_state::set_task(&state, task, cx);
}

const PHPSTAN_BASELINE: &str = "phpstan-baseline.neon";

/// Whether the project's PHPStan config names its baseline file, and it is there.
fn has_baseline(root: &Path) -> bool {
    root.join(PHPSTAN_BASELINE).is_file()
        && find_config(root, PHPSTAN_CONFIGS)
            .and_then(|config| zenith_php_tools::read_regular(&config, RULESET_MAX))
            .is_some_and(|text| String::from_utf8_lossy(&text).contains(PHPSTAN_BASELINE))
}

/// Trust asked again, for git calls made after an await.
fn trusted_now(
    project: &Entity<Project>,
    worktree_id: WorktreeId,
    cx: &mut gpui::AsyncWindowContext,
) -> bool {
    cx.update(|_, cx| zenith_php_tools::worktree_trusted(project, worktree_id, cx))
        .unwrap_or(false)
}

/// "Since branch" turns the switch on and inspects the branch's files and git's
/// changes; "changed files" turns it off and inspects git's changes.
fn inspect_git_scope(
    workspace: &mut Workspace,
    scope: Scope,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    let project = workspace.project().clone();
    let folders: Vec<(WorktreeId, PathBuf)> = project
        .read(cx)
        .visible_worktrees(cx)
        .filter(|worktree| !worktree.read(cx).is_single_file())
        .map(|worktree| {
            (
                worktree.read(cx).id(),
                worktree.read(cx).abs_path().to_path_buf(),
            )
        })
        .collect();
    if folders.is_empty() {
        return notify(workspace, "Open a folder first.".into(), Color::Accent, cx);
    }
    // Refused before the switch is touched.
    let Some(state) = run_state::start(&project, Some(scope), Job::Inspect, false, cx) else {
        return refuse_busy(workspace, cx);
    };
    let since = scope == Scope::SinceBranch;
    for (_, root) in &folders {
        new_since_branch::set_on(root, since, cx);
    }
    // SECURITY: git runs a project's `.git/config`, so trusted folders only.
    let mut trusted = Vec::new();
    for (worktree_id, root) in folders {
        if zenith_php_tools::worktree_trusted(&project, worktree_id, cx) {
            let base = since_base_for(&project, worktree_id, cx);
            trusted.push((worktree_id, root, base));
        }
    }
    if trusted.is_empty() {
        state.update(cx, |run, cx| {
            let message = "The project is not trusted.".to_string();
            if since {
                run.base = Some(Err(message));
            } else {
                run.listing_error = Some(message);
            }
            run.begin(Vec::new(), cx);
            run.finish(cx);
        });
        return;
    }
    let max_parallel = InspectionSettings::get_global(cx).max_parallel;
    let run = state.clone();
    let task = cx.spawn_in(window, async move |workspace, cx| {
        let mut files = Vec::new();
        let mut bases = std::collections::HashMap::new();
        for (worktree_id, root, base) in trusted {
            if let Some(base) = base {
                bases.insert(worktree_id, base.clone());
                let found = match base.await {
                    Ok(name) if trusted_now(&project, worktree_id, cx) => {
                        let (found, listed) = cx
                            .background_spawn({
                                let root = root.clone();
                                async move {
                                    let merge_base = since_branch::merge_base(&root, &name)
                                        .await
                                        .map_err(|message| log::warn!("inspections: {message}"))
                                        .ok();
                                    let listed = since_branch::branch_php_files(&root, &name).await;
                                    let baseline = has_baseline(&root);
                                    let found = Base {
                                        name,
                                        merge_base,
                                        baseline,
                                    };
                                    (found, listed)
                                }
                            })
                            .await;
                        match listed {
                            Ok(listed) => {
                                files.extend(listed.into_iter().map(|file| (worktree_id, file)))
                            }
                            Err(message) => {
                                run.update(cx, |run, _| run.listing_error = Some(message))
                            }
                        }
                        Some(Ok(found))
                    }
                    Ok(_) => None,
                    Err(message) => Some(Err(message)),
                };
                run.update(cx, |run, cx| {
                    if run.base.is_none() {
                        run.base = found;
                        cx.notify();
                    }
                });
            }
            if !trusted_now(&project, worktree_id, cx) {
                continue;
            }
            let changes = cx
                .background_spawn(async move {
                    git_changes(&root)
                        .await
                        .map(|(toplevel, status)| changed_php_files_in(&root, &toplevel, &status))
                })
                .await;
            match changes {
                Ok(changed) => files.extend(changed.into_iter().map(|file| (worktree_id, file))),
                Err(message) => run.update(cx, |run, _| run.listing_error = Some(message)),
            }
        }
        let mut seen = HashSet::new();
        files.retain(|file| seen.insert(file.clone()));
        inspect_files(
            project,
            files,
            None,
            max_parallel,
            bases,
            run,
            workspace,
            cx,
        )
        .await;
    });
    run_state::set_task(&state, task, cx);
}

fn inspect_current_file(
    workspace: &mut Workspace,
    quiet: bool,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    let project = workspace.project().clone();
    if !project.read(cx).is_local() {
        return notify(
            workspace,
            "PHP tools run on local projects only.".into(),
            Color::Accent,
            cx,
        );
    }
    let Some(item) = workspace.active_item(cx) else {
        return;
    };
    let Some(project_path) = item.project_path(cx) else {
        return;
    };
    if project_path.path.extension() != Some("php") {
        return notify(
            workspace,
            "PHPCS and PHPStan inspect PHP files.".into(),
            Color::Accent,
            cx,
        );
    }
    if item.is_dirty(cx) {
        return notify(
            workspace,
            "Save the file first; the tools read the saved file.".into(),
            Color::Accent,
            cx,
        );
    }
    if let Some(message) = untrusted_message(&project, project_path.worktree_id, cx) {
        return notify(workspace, message.into(), Color::Warning, cx);
    }
    let Some(abs_path) = project.read(cx).absolute_path(&project_path, cx) else {
        return;
    };
    let name = abs_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let files = vec![(project_path.worktree_id, abs_path)];
    let Some(state) = run_state::start(&project, Some(Scope::CurrentFile), Job::Inspect, false, cx)
    else {
        return refuse_busy(workspace, cx);
    };
    let max_parallel = InspectionSettings::get_global(cx).max_parallel;
    let message = (!quiet).then(|| format!("Inspecting {name}."));
    let run = state.clone();
    let task = cx.spawn_in(window, async move |workspace, cx| {
        inspect_files(
            project,
            files,
            message,
            max_parallel,
            Default::default(),
            run,
            workspace,
            cx,
        )
        .await;
    });
    run_state::set_task(&state, task, cx);
}

/// Every PHP file in the project's trusted local folders.
pub fn project_php_files(
    project: &Entity<Project>,
    cx: &mut App,
) -> (Vec<(WorktreeId, PathBuf)>, usize) {
    let mut files = Vec::new();
    let mut untrusted = 0;
    let worktree_ids = project
        .read(cx)
        .visible_worktrees(cx)
        .map(|worktree| worktree.read(cx).id())
        .collect::<Vec<_>>();
    for worktree_id in worktree_ids {
        if !zenith_php_tools::worktree_trusted(project, worktree_id, cx) {
            untrusted += 1;
            continue;
        }
        let root = ProjectPath {
            worktree_id,
            path: util::rel_path::RelPath::empty().into(),
        };
        files.extend(folder_php_files(project, &root, cx));
    }
    (files, untrusted)
}

fn inspect_project(
    workspace: &mut Workspace,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    let project = workspace.project().clone();
    if !project.read(cx).is_local() {
        return notify(
            workspace,
            "PHP tools run on local projects only.".into(),
            Color::Accent,
            cx,
        );
    }
    let (files, untrusted) = project_php_files(&project, cx);
    if files.is_empty() && untrusted > 0 {
        return notify(
            workspace,
            "Trust this project to run its PHP tools.".into(),
            Color::Warning,
            cx,
        );
    }
    let message = match files.len() {
        0 => "No PHP files in this project.".to_string(),
        1 => "Inspecting 1 PHP file.".to_string(),
        count => format!("Inspecting {count} PHP files."),
    };
    let Some(state) = run_state::start(&project, Some(Scope::Project), Job::Inspect, false, cx)
    else {
        return refuse_busy(workspace, cx);
    };
    let max_parallel = InspectionSettings::get_global(cx).max_parallel;
    let run = state.clone();
    let task = cx.spawn_in(window, async move |workspace, cx| {
        inspect_files(
            project,
            files,
            Some(message),
            max_parallel,
            Default::default(),
            run,
            workspace,
            cx,
        )
        .await;
    });
    run_state::set_task(&state, task, cx);
}

/// What a run tells the user: tool failures, and notices that are not failures.
#[derive(Default)]
pub struct Report {
    pub errors: Vec<String>,
    pub notes: Vec<String>,
    /// The analyzers that failed, for the run's state.
    pub failures: Vec<(Analyzer, Failure)>,
}

/// Title and message of the failures toast.
fn failure_parts(errors: &[String]) -> (&'static str, String) {
    ("PHP inspections failed", errors.join("\n"))
}

/// Shows each distinct tool failure and notice once per session, so a broken
/// ruleset does not raise a notification on every save.
fn report_run(workspace: &mut Workspace, report: Report, cx: &mut gpui::Context<Workspace>) {
    let notes = unseen_errors(&mut cx.default_global::<ShownErrors>().0, report.notes);
    if !notes.is_empty() {
        notify_once::<ShownNotes>(workspace, notes.join("\n"), cx);
    }
    let new = unseen_errors(&mut cx.default_global::<ShownErrors>().0, report.errors);
    if !new.is_empty() {
        workspace.show_notification(
            workspace::notifications::NotificationId::unique::<ShownErrors>(),
            cx,
            |cx| {
                cx.new(|cx| {
                    let (title, message) = failure_parts(&new);
                    workspace::notifications::simple_message_notification::MessageNotification::zenith(
                        title,
                        Some(message.into()),
                        IconName::XCircle,
                        Color::Error,
                        cx,
                    )
                })
            },
        );
    }
}

#[derive(Default)]
struct ShownErrors(std::collections::HashSet<String>);

/// Id of the notice notification, apart from the failures one.
struct ShownNotes;

fn notify_once<Id: 'static>(
    workspace: &mut Workspace,
    message: String,
    cx: &mut gpui::Context<Workspace>,
) {
    workspace.show_notification(
        workspace::notifications::NotificationId::unique::<Id>(),
        cx,
        |cx| {
            cx.new(|cx| {
                workspace::notifications::simple_message_notification::MessageNotification::zenith(
                    message,
                    None,
                    IconName::Info,
                    Color::Accent,
                    cx,
                )
            })
        },
    );
}

/// Why the tools do not run on a file in this worktree; `None` when they may.
fn untrusted_message(
    project: &Entity<Project>,
    worktree_id: WorktreeId,
    cx: &mut App,
) -> Option<&'static str> {
    trust_message(zenith_php_tools::worktree_trust(project, worktree_id, cx))
}

const OUTSIDE_FILE_MESSAGE: &str =
    "This file is outside your trusted folders. Open its folder to run its PHP tools.";

fn trust_message(trust: zenith_php_tools::Trust) -> Option<&'static str> {
    match trust {
        zenith_php_tools::Trust::Trusted => None,
        zenith_php_tools::Trust::Untrusted => Some("Trust this project to run its PHP tools."),
        zenith_php_tools::Trust::OutsideTrustedFolders => Some(OUTSIDE_FILE_MESSAGE),
    }
}

const PHP_NOT_FOUND: &str = "PHP was not found.";

/// The errors not shown yet, now marked shown.
pub fn unseen_errors(
    shown: &mut std::collections::HashSet<String>,
    errors: Vec<String>,
) -> Vec<String> {
    errors
        .into_iter()
        .filter(|error| shown.insert(error.clone()))
        .collect()
}

/// A run that worked: its old failures may be shown again if they come back.
pub fn forget(shown: &mut std::collections::HashSet<String>, prefix: &str) {
    shown.retain(|error| !error.starts_with(prefix));
}

fn forget_errors(prefix: &str, cx: &mut App) {
    if cx.has_global::<ShownErrors>() {
        forget(&mut cx.global_mut::<ShownErrors>().0, prefix);
    }
}

impl gpui::Global for ShownErrors {}

/// Where to look for PHP and tools; tests set it instead of changing `PATH`.
#[derive(Clone)]
pub struct ToolEnvironment {
    pub php_candidates: Vec<PathBuf>,
    pub path_dirs: Vec<PathBuf>,
}

impl gpui::Global for ToolEnvironment {}

fn tool_environment(cx: &App) -> ToolEnvironment {
    cx.try_global::<ToolEnvironment>()
        .cloned()
        .unwrap_or_else(|| {
            let (php_candidates, path_dirs) = zenith_php_tools::environment();
            ToolEnvironment {
                php_candidates,
                path_dirs,
            }
        })
}

fn notify(
    workspace: &mut Workspace,
    message: String,
    color: Color,
    cx: &mut gpui::Context<Workspace>,
) {
    #[cfg(test)]
    tests::NOTICES.with(|notices| notices.borrow_mut().push(message.clone()));
    workspace.show_notification(
        workspace::notifications::NotificationId::unique::<FixFileWithPhpcbf>(),
        cx,
        |cx| {
            cx.new(|cx| {
                workspace::notifications::simple_message_notification::MessageNotification::zenith(
                    message,
                    None,
                    zenith_php_tools::notice_icon(color),
                    color,
                    cx,
                )
            })
        },
    );
}

fn fix_current_file(
    workspace: &mut Workspace,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    let project = workspace.project().clone();
    if !project.read(cx).is_local() {
        return notify(
            workspace,
            "PHP tools run on local projects only.".into(),
            Color::Accent,
            cx,
        );
    }
    let Some(item) = workspace.active_item(cx) else {
        return;
    };
    let Some(project_path) = item.project_path(cx) else {
        return;
    };
    if project_path.path.extension() != Some("php") {
        return notify(
            workspace,
            "PHPCBF fixes PHP files.".into(),
            Color::Accent,
            cx,
        );
    }
    if item.is_dirty(cx) {
        return notify(
            workspace,
            "Save the file first; PHPCBF fixes the saved file.".into(),
            Color::Accent,
            cx,
        );
    }
    let worktree_id = project_path.worktree_id;
    if let Some(message) = untrusted_message(&project, worktree_id, cx) {
        return notify(workspace, message.into(), Color::Warning, cx);
    }
    let Some(abs_path) = project.read(cx).absolute_path(&project_path, cx) else {
        return;
    };
    fix::fix_the_file(workspace, (worktree_id, abs_path), window, cx)
}

pub fn init(cx: &mut App) {
    InspectionSettings::register(cx);
    if !InspectionSettings::get_global(cx).enabled {
        return;
    }
    cx.set_global(run_state::Enabled);
    cx.observe_new(|editor: &mut editor::Editor, _, cx| {
        if editor.mode().is_full() && editor.project().is_some() {
            editor.add_code_action_provider(std::rc::Rc::new(SuppressProvider));
            // The fix runs on the active file, so only an editor that is that
            // one file may offer it (not search results or a diff).
            if editor.buffer().read(cx).is_singleton() {
                editor.add_code_action_provider(std::rc::Rc::new(PhpcbfProvider));
            }
        }
    })
    .detach();
    cx.observe_new(|workspace: &mut Workspace, _, cx| {
        workspace.register_action(|workspace, _: &FixFileWithPhpcbf, window, cx| {
            fix_current_file(workspace, window, cx)
        });
        workspace.register_action(|workspace, _: &InspectChangedFiles, window, cx| {
            inspect_changed_files(workspace, window, cx)
        });
        workspace.register_action(|workspace, _: &InspectCurrentFile, window, cx| {
            inspect_current_file(workspace, false, window, cx)
        });
        workspace.register_action(|workspace, _: &InspectProject, window, cx| {
            inspect_project(workspace, window, cx)
        });
        workspace.register_action(|workspace, _: &ToggleNewSinceBranch, window, cx| {
            new_since_branch::toggle(workspace, window, cx)
        });
        workspace.register_action(|workspace, _: &UndoLastFix, window, cx| {
            fix::undo_last_fix(workspace, window, cx)
        });
        workspace.register_action(|workspace, _: &StopInspection, _, cx| {
            let project = workspace.project().clone();
            run_state(&project, cx).update(cx, |run, cx| run.stop(cx));
        });
        // A run's task holds the project, so it has to be ended with the window.
        let project_id = workspace.project().entity_id();
        cx.on_release(move |_, cx| run_state::release(project_id, cx))
            .detach();
        if let Some(store) = TrustedWorktrees::try_get_global(cx) {
            cx.subscribe(&store, |workspace, _, event, cx| {
                let project = workspace.project();
                if let TrustedWorktreesEvent::Restricted(_, paths) = event
                    && paths.iter().any(|path| {
                        matches!(path, PathTrust::Worktree(id)
                            if project.read(cx).worktree_for_id(*id, cx).is_some())
                    })
                {
                    run_state::drop_on_save(project.entity_id(), cx);
                }
            })
            .detach();
        }
        workspace.register_action(
            |workspace, _: &zed_actions::zenith_inspections::InspectFolder, window, cx| {
                inspect_folder(workspace, window, cx)
            },
        );
        let project = workspace.project().clone();
        if !project.read(cx).is_local() {
            return;
        }
        let buffer_store = project.read(cx).buffer_store().clone();
        cx.subscribe(&buffer_store, move |_, _, event, cx| {
            if let BufferStoreEvent::BufferAdded(buffer) = event {
                let project = project.clone();
                cx.subscribe(buffer, move |_, buffer, event, cx| {
                    on_buffer_event(&project, &buffer, event, cx.entity().downgrade(), cx)
                })
                .detach();
            }
        })
        .detach();
    })
    .detach();
}

/// Saving a PHP file runs the analyzers, unless `run_on_save` is off.
fn on_buffer_event(
    project: &Entity<Project>,
    buffer: &Entity<Buffer>,
    event: &BufferEvent,
    workspace: gpui::WeakEntity<Workspace>,
    cx: &mut App,
) {
    if matches!(event, BufferEvent::Saved)
        && InspectionSettings::get_global(cx).run_on_save
        && !saved_by_a_fix(project, buffer, cx)
    {
        inspect(project, buffer, workspace, cx);
    }
}

/// A fix saves its files itself and then inspects each, a few at a time.
fn saved_by_a_fix(project: &Entity<Project>, buffer: &Entity<Buffer>, cx: &App) -> bool {
    let Some(state) = run_state::existing(project.entity_id(), cx) else {
        return false;
    };
    buffer_path(project, buffer.read(cx), cx)
        .is_some_and(|path| state.read(cx).saving.contains(&path))
}

fn buffer_path(project: &Entity<Project>, buffer: &Buffer, cx: &App) -> Option<PathBuf> {
    let file = buffer.file()?;
    let worktree = project.read(cx).worktree_for_id(file.worktree_id(cx), cx)?;
    Some(worktree.read(cx).absolutize(file.path()))
}

/// The latest run per file, numbered from one counter for all files so a number is
/// never reused; a slow older run sees a different number and drops its results.
#[derive(Default)]
struct Generations {
    next: u64,
    latest: std::collections::HashMap<PathBuf, u64>,
}

impl gpui::Global for Generations {}

fn next_generation(path: &Path, cx: &mut App) -> u64 {
    let generations = cx.default_global::<Generations>();
    generations.next += 1;
    let generation = generations.next;
    generations.latest.insert(path.to_path_buf(), generation);
    generation
}

fn current_generation(path: &Path, cx: &App) -> u64 {
    cx.try_global::<Generations>()
        .and_then(|generations| generations.latest.get(path).copied())
        .unwrap_or(0)
}

/// Forgets a file once its latest run has finished.
fn finish_generation(path: &Path, generation: u64, cx: &mut App) {
    let latest = &mut cx.default_global::<Generations>().latest;
    if latest.get(path) == Some(&generation) {
        latest.remove(path);
    }
}

/// Runs the analyzers on a saved PHP file in a trusted local worktree.
pub fn inspect(
    project: &Entity<Project>,
    buffer: &Entity<Buffer>,
    workspace: gpui::WeakEntity<Workspace>,
    cx: &mut App,
) {
    let Some(file) = buffer.read(cx).file().cloned() else {
        return;
    };
    let worktree_id = file.worktree_id(cx);
    let Some(worktree) = project.read(cx).worktree_for_id(worktree_id, cx) else {
        return;
    };
    // A file opened on its own is its worktree's root, with an empty relative path.
    let abs_path = worktree.read(cx).absolutize(file.path());
    if abs_path
        .extension()
        .is_none_or(|extension| extension != "php")
    {
        return;
    }
    let run = inspect_path(project, worktree_id, abs_path.clone(), cx);
    let key = (project.entity_id(), abs_path);
    let running = cx.default_global::<Running>();
    running.next += 1;
    let id = running.next;
    let task = cx.spawn({
        let key = key.clone();
        async move |cx| {
            let report = run.await;
            workspace
                .update(cx, |workspace, cx| report_run(workspace, report, cx))
                .ok();
            cx.update(|cx| {
                let tasks = &mut cx.default_global::<Running>().tasks;
                if tasks.get(&key).is_some_and(|(running, _)| *running == id) {
                    tasks.remove(&key);
                }
            });
        }
    });
    // Replacing the previous run drops it, which kills its tool processes.
    cx.default_global::<Running>().tasks.insert(key, (id, task));
}

/// The in-flight on-save run per project and file.
#[derive(Default)]
struct Running {
    next: u64,
    tasks: std::collections::HashMap<(gpui::EntityId, PathBuf), (u64, gpui::Task<()>)>,
}

impl gpui::Global for Running {}

/// The default-branch lookup for a folder, when "new since branch" is on there.
fn since_base_for(
    project: &Entity<Project>,
    worktree_id: WorktreeId,
    cx: &mut App,
) -> Option<new_since_branch::SharedBase> {
    let worktree = project.read(cx).worktree_for_id(worktree_id, cx)?;
    let root = worktree_folder(&worktree, cx);
    new_since_branch::is_on(&root, cx)
        .then(|| new_since_branch::base_branch(project, worktree_id, cx).shared())
}

/// Whether "new since branch" is on for `project`.
pub fn is_since_branch_on(project: &Entity<Project>, cx: &mut App) -> bool {
    new_since_branch::is_on_in(project, cx)
}

/// Puts "new since branch" at `on` and checks the files with findings again.
pub fn set_since_branch(
    on: bool,
    workspace: &mut Workspace,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<Workspace>,
) {
    new_since_branch::set(on, workspace, window, cx);
}

/// Stands in for a run that left findings out, which needs git and the tools.
#[cfg(any(test, feature = "test-support"))]
pub fn set_hidden_findings(path: &Path, count: usize, cx: &mut App) {
    new_since_branch::set_hidden(path, count, cx);
}

/// Calls `changed` after a count of [`hidden_findings`] changed, or the switch did.
pub fn observe_hidden_findings<T: 'static>(
    cx: &mut gpui::Context<T>,
    changed: impl FnMut(&mut T, &mut gpui::Context<T>) + 'static,
) -> gpui::Subscription {
    cx.observe_global::<new_since_branch::NewSinceBranch>(changed)
}

/// How many findings on old lines "new since branch" left out of `paths`.
pub fn hidden_findings(paths: &[PathBuf], cx: &App) -> usize {
    new_since_branch::hidden_count(paths, cx)
}

/// Runs the analyzers on one file under a worktree root, open or not.
pub fn inspect_path(
    project: &Entity<Project>,
    worktree_id: WorktreeId,
    abs_path: PathBuf,
    cx: &mut App,
) -> gpui::Task<Report> {
    let since_base = since_base_for(project, worktree_id, cx);
    inspect_path_with(project, worktree_id, abs_path, since_base, cx)
}

/// `inspect_path` with the base already looked up (`Some` when "new since branch"
/// is on), so a batch looks it up once.
fn inspect_path_with(
    project: &Entity<Project>,
    worktree_id: WorktreeId,
    abs_path: PathBuf,
    since_base: Option<new_since_branch::SharedBase>,
    cx: &mut App,
) -> gpui::Task<Report> {
    let Some(worktree) = project.read(cx).worktree_for_id(worktree_id, cx) else {
        return gpui::Task::ready(Report::default());
    };
    // Remote paths are not local files, and local tools must not run on them.
    if !project.read(cx).is_local() {
        return gpui::Task::ready(Report::default());
    }
    match zenith_php_tools::worktree_trust(project, worktree_id, cx) {
        zenith_php_tools::Trust::Trusted => {}
        zenith_php_tools::Trust::Untrusted => return gpui::Task::ready(Report::default()),
        // Said once per file and session: the note names the file.
        zenith_php_tools::Trust::OutsideTrustedFolders => {
            let name = abs_path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            return gpui::Task::ready(Report {
                notes: vec![format!(
                    "{name} is outside your trusted folders. Open its folder to run its PHP tools."
                )],
                ..Report::default()
            });
        }
    }
    let root = worktree_folder(&worktree, cx);
    let environment = tool_environment(cx);
    let lsp_store = project.read(cx).lsp_store();
    let analyzers = InspectionSettings::get_global(cx).analyzers();
    let generation = next_generation(&abs_path, cx);
    let planned = analyzers.clone();
    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        let results = cx
            .background_spawn(async move {
                let path_dirs = environment.path_dirs;
                let Some((php, _)) =
                    zenith_php_tools::find_php(&executor, &environment.php_candidates).await
                else {
                    return Err(abs_path);
                };
                let managed = profile_bin(&root);
                let mut results = Vec::new();
                for analyzer in analyzers {
                    if let Some(result) = run_findings(
                        analyzer,
                        &root,
                        &abs_path,
                        &php,
                        managed.as_deref(),
                        &path_dirs,
                    )
                    .await
                    {
                        // Tools report real paths; a symlinked root (macOS /var) differs.
                        let real = std::fs::canonicalize(&abs_path).ok();
                        let result = result.map(|(problems, fixable)| {
                            let problems = problems
                                .into_iter()
                                .filter(|problem| {
                                    problem.path == abs_path
                                        || real.is_some()
                                            && std::fs::canonicalize(&problem.path).ok() == real
                                })
                                .collect::<Vec<_>>();
                            (problems, fixable)
                        });
                        results.push((analyzer, result));
                    }
                }
                // The base lookup has been running beside the tools. Git only runs
                // with a base, which `base_branch` gives trusted folders alone.
                let mut base_note = None;
                let new_lines = match since_base {
                    Some(base) if !results.is_empty() => match base.await {
                        Ok(base) => Some(since_branch::new_lines(&root, &base, &abs_path).await),
                        Err(message) => {
                            base_note = Some(new_since_branch::fallback_message(&message));
                            None
                        }
                    },
                    _ => None,
                };
                Ok((abs_path, results, new_lines, base_note))
            })
            .await;
        let (abs_path, results, new_lines, base_note) = match results {
            Ok(found) => found,
            Err(abs_path) => {
                cx.update(|cx| finish_generation(&abs_path, generation, cx));
                log::warn!("inspections: PHP was not found");
                return Report {
                    errors: vec![PHP_NOT_FOUND.to_string()],
                    notes: Vec::new(),
                    failures: planned
                        .into_iter()
                        .map(|analyzer| {
                            let failure = Failure {
                                code: None,
                                text: PHP_NOT_FOUND.to_string(),
                            };
                            (analyzer, failure)
                        })
                        .collect(),
                };
            }
        };
        let mut report = Report {
            notes: base_note.into_iter().collect(),
            ..Report::default()
        };
        let new_lines = match new_lines {
            Some((new_lines, message)) => {
                report
                    .notes
                    .extend(message.map(|message| new_since_branch::fallback_message(&message)));
                new_lines
            }
            None => since_branch::NewLines::All,
        };
        lsp_store.update(cx, |lsp_store, cx| {
            // A newer save of this file is running; its results win.
            if current_generation(&abs_path, cx) != generation {
                return;
            }
            finish_generation(&abs_path, generation, cx);
            forget_errors(PHP_NOT_FOUND, cx);
            let mut hidden = 0;
            let none_fixable = HashSet::new();
            for analyzer in [Analyzer::Phpcs, Analyzer::Phpstan] {
                // An analyzer that did not run (switched off, no tool, no config)
                // clears its old findings; a failed run keeps them.
                let (mine, fixable) = match results.iter().find(|(ran, _)| *ran == analyzer) {
                    None => (Vec::new(), &none_fixable),
                    Some((_, Ok((problems, fixable)))) => {
                        forget_errors(analyzer.name(), cx);
                        let shown = new_since_branch::keep_new(problems.clone(), &new_lines);
                        hidden += problems.len() - shown.len();
                        (shown, fixable)
                    }
                    Some((_, Err(error))) => {
                        log::warn!("{}: {error:#}", analyzer.name());
                        report
                            .errors
                            .push(format!("{}: {error:#}", analyzer.name()));
                        report.failures.push((analyzer, failure_of(error)));
                        continue;
                    }
                };
                push_findings(lsp_store, analyzer, &abs_path, &mine, fixable, cx).log_err();
            }
            new_since_branch::set_hidden(&abs_path, hidden, cx);
        });
        report
    })
}

#[cfg(test)]
mod tests;
