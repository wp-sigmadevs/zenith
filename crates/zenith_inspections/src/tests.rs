use super::*;
use gpui::TestAppContext;
use std::{fs, os::unix::fs::PermissionsExt as _};

const PHPCS: &str = include_str!("../fixtures/phpcs-wordpress.json");
const PHPSTAN: &str = include_str!("../fixtures/phpstan.json");

// Real PHPStan 2.1.40 runs over src/a.php (two undefined variables, one in
// phpstan-baseline.neon) with paths rewritten to /project.
const PHPSTAN_BASELINE_SINGLE: &str = include_str!("../fixtures/phpstan-baseline-single-file.json");
const PHPSTAN_BASELINE_WHOLE: &str =
    include_str!("../fixtures/phpstan-baseline-whole-project.json");

#[test]
fn test_phpcs_report_after_php_deprecation_notices() {
    let problems = parse_phpcs(PHPCS).unwrap();
    assert_eq!(problems.len(), 19);
    assert_eq!(
        problems[3],
        Problem {
            path: PathBuf::from("/project/a.php"),
            line: 2,
            column: 19,
            severity: Severity::Error,
            end_column: None,
            message: "Expected 1 space before opening brace; found 0".into(),
            rule: Some(
                "Generic.Functions.OpeningFunctionBraceKernighanRitchie.SpaceBeforeBrace".into()
            ),
        }
    );
    assert!(
        problems
            .iter()
            .any(|problem| problem.severity == Severity::Warning)
    );
}

#[test]
fn test_phpstan_report_with_trait_context_and_tip() {
    let problems = parse_phpstan(PHPSTAN).unwrap();
    let summary: Vec<_> = problems
        .iter()
        .map(|problem| {
            (
                problem.path.to_str().unwrap(),
                problem.line,
                problem.rule.as_deref().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("/project/a.php", 2, "missingType.return"),
            ("/project/a.php", 2, "missingType.parameter"),
            ("/project/a.php", 7, "function.notFound"),
            ("/project/a.php", 5, "return.type"),
        ]
    );
    assert!(problems[2].message.ends_with("discovering-symbols"));
}

#[test]
fn test_phpstan_baseline_hides_ignored_findings() {
    // The baseline entry for `$undefined_old` is gone from the report; only the
    // finding outside the baseline reaches the editor.
    let problems = parse_phpstan(PHPSTAN_BASELINE_SINGLE).unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].message, "Undefined variable: $undefined_new");
    assert_eq!(problems[0].line, 6);
    // A fully baselined file is an empty report.
    let clean = r#"{"totals":{"errors":0,"file_errors":0},"files":{},"errors":[]}"#;
    assert_eq!(parse_phpstan(clean).unwrap(), Vec::new());
}

#[test]
fn test_phpstan_baseline_unmatched_patterns() {
    // Whole-project runs put a path-scoped stale entry in the file's messages
    // (`ignore.unmatched`, no line) and a global one in top-level `errors`.
    // Neither becomes a problem; single-file runs report neither.
    let problems = parse_phpstan(PHPSTAN_BASELINE_WHOLE).unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].rule.as_deref(), Some("variable.undefined"));
}

#[test]
fn test_clean_phpstan_runs() {
    let note = "Note: Using configuration file /p/phpstan.neon.\n";
    for files in ["{}", "[]"] {
        let output = format!(
            r#"{note}{{"totals":{{"errors":0,"file_errors":0}},"files":{files},"errors":[]}}"#
        );
        assert_eq!(parse_phpstan(&output).unwrap(), Vec::new());
    }
    assert!(parse_phpstan("Fatal error: out of memory").is_err());
}

#[test]
fn test_arguments_follow_the_project_config() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("a.php");
    let phpcs = |kind| {
        Analyzer::Phpcs
            .args(root.path(), kind, &file)
            .unwrap()
            .into_iter()
            .map(|arg| arg.into_string().unwrap())
            .collect::<Vec<_>>()
    };
    let wordpress = phpcs(ProjectKind::WordPress);
    assert!(wordpress.contains(&"--standard=WordPress".to_string()));
    assert_eq!(wordpress.last(), Some(&file.to_str().unwrap().to_string()));
    assert!(phpcs(ProjectKind::Laravel).contains(&"--standard=PSR12".to_string()));
    assert_eq!(
        Analyzer::Phpstan.args(root.path(), ProjectKind::Php, &file),
        None
    );

    fs::write(root.path().join("phpcs.xml.dist"), "").unwrap();
    fs::write(root.path().join("phpstan.neon"), "").unwrap();
    // The root's ruleset is named, so PHPCS does not search for one.
    let standards: Vec<_> = phpcs(ProjectKind::WordPress)
        .into_iter()
        .filter(|arg| arg.starts_with("--standard"))
        .collect();
    assert_eq!(standards, ["--standard=phpcs.xml.dist".to_string()]);
    assert!(
        Analyzer::Phpstan
            .args(root.path(), ProjectKind::Php, &file)
            .is_some()
    );
}

#[test]
fn test_php_scripts_run_through_php() {
    let dir = tempfile::tempdir().unwrap();
    let php = Path::new("/herd/php");
    let script = dir.path().join("phpcs");
    fs::write(&script, "#!/usr/bin/env php\n<?php\n").unwrap();
    assert_eq!(
        launch(php, &script),
        (
            php.to_path_buf(),
            vec![
                "-d".into(),
                "opcache.enable_cli=0".into(),
                script.clone().into()
            ]
        )
    );
    let native = dir.path().join("native");
    fs::write(&native, "#!/bin/sh\n").unwrap();
    assert_eq!(launch(php, &native), (native.clone(), Vec::new()));
}

#[gpui::test]
async fn test_run_reads_the_report_from_the_project_tool(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("vendor/bin");
    fs::create_dir_all(&bin).unwrap();
    let tool = bin.join("phpcs");
    // Prints the real report and exits 2, as phpcs does when it finds errors. From a
    // file: `sh` puts a here document in /tmp, which the sandbox denies.
    fs::write(root.path().join("report"), PHPCS).unwrap();
    fs::write(&tool, "#!/bin/sh\ncat report\nexit 2\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    let file = root.path().join("a.php");
    cx.executor().allow_parking();
    let problems = cx
        .background_spawn(async move {
            run(
                Analyzer::Phpcs,
                root.path(),
                &file,
                Path::new("/no/php"),
                None,
                &[],
            )
            .await
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(problems.len(), 19);
}

#[gpui::test]
async fn test_each_analyzer_replaces_only_its_own_diagnostics(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = settings::SettingsStore::test(cx);
        cx.set_global(settings);
    });
    let fs = project::FakeFs::new(cx.executor());
    fs.insert_tree(
        "/project",
        serde_json::json!({ "a.php": "<?php\nfunction foo( $a ){\n  return $a+1;\n}\n" }),
    )
    .await;
    let project = Project::test(fs, [Path::new("/project")], cx).await;
    let buffer = project
        .update(cx, |project, cx| {
            project.open_local_buffer("/project/a.php", cx)
        })
        .await
        .unwrap();
    let push = |analyzer: Analyzer, problems: Vec<Problem>, cx: &mut TestAppContext| {
        project.update(cx, |project, cx| {
            project.lsp_store().update(cx, |lsp_store, cx| {
                push_diagnostics(
                    lsp_store,
                    analyzer,
                    &PathBuf::from("/project/a.php"),
                    &problems,
                    cx,
                )
                .unwrap();
            })
        });
    };
    let problem = |line, column, message: &str| Problem {
        path: PathBuf::from("/project/a.php"),
        line,
        column,
        severity: Severity::Error,
        end_column: None,
        message: message.into(),
        rule: None,
    };
    push(Analyzer::Phpcs, vec![problem(2, 19, "brace")], cx);
    push(Analyzer::Phpstan, vec![problem(2, 1, "no return type")], cx);
    push(Analyzer::Phpcs, vec![problem(3, 3, "indent")], cx);
    cx.run_until_parked();

    let diagnostics = buffer.read_with(cx, |buffer, _| {
        let snapshot = buffer.snapshot();
        let mut diagnostics: Vec<_> = snapshot
            .diagnostics_in_range::<_, text::Point>(0..snapshot.len(), false)
            .map(|entry| {
                (
                    entry.range.start,
                    entry.diagnostic.source.clone().unwrap(),
                    entry.diagnostic.message.to_string(),
                )
            })
            .collect();
        diagnostics.sort();
        diagnostics
    });
    assert_eq!(
        diagnostics,
        [
            (
                text::Point::new(1, 0),
                "phpstan".into(),
                "no return type".into()
            ),
            (text::Point::new(2, 2), "phpcs".into(), "indent".into()),
        ]
    );
}

#[gpui::test]
fn test_older_run_is_stale_after_a_newer_save(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let first = next_generation(Path::new("/a.php"), cx);
        let second = next_generation(Path::new("/a.php"), cx);
        let other = next_generation(Path::new("/b.php"), cx);
        assert_ne!(current_generation(Path::new("/a.php"), cx), first);
        assert_eq!(current_generation(Path::new("/a.php"), cx), second);
        assert_eq!(current_generation(Path::new("/b.php"), cx), other);
    });
}

#[test]
fn test_phpcs_tab_columns_become_character_columns() {
    // Two tabs then `$x`: PHPCS says column 9, the editor's third character.
    assert_eq!(char_column("\t\t$x  = 1;", 9, 4), 3);
    assert_eq!(char_column("\t\t$x  = 1;", 1, 4), 1);
    // Real phpcs: the alignment warning on `=` is column 13 by default, 7 with --tab-width=0.
    assert_eq!(char_column("\t\t$x  = 1;", 13, 4), 7);
    // A tab after two characters only reaches the next stop.
    assert_eq!(char_column("ab\tc", 5, 4), 4);
    assert_eq!(char_column("no tabs", 4, 4), 4);
    // Past the end of the line stays on the line.
    assert_eq!(char_column("\t", 99, 4), 2);

    let mut problems = vec![Problem {
        path: PathBuf::from("/p/a.php"),
        line: 2,
        column: 9,
        severity: Severity::Error,
        end_column: None,
        message: String::new(),
        rule: None,
    }];
    fix_tab_columns(&mut problems, "<?php\n\t\t$x = 1;\n", 4);
    assert_eq!(problems[0].column, 3);
}

#[test]
fn test_tab_width_comes_from_the_project_ruleset() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(ruleset_tab_width(root.path()), 4);
    fs::write(
        root.path().join("phpcs.xml"),
        r#"<ruleset><arg name="tab-width" value="2"/><rule ref="PSR12"/></ruleset>"#,
    )
    .unwrap();
    assert_eq!(ruleset_tab_width(root.path()), 2);
    assert_eq!(tab_width_in(r#"<arg name="tab-width" value="0"/>"#), None);
    assert_eq!(tab_width_in("<ruleset/>"), None);
    assert_eq!(char_column("\t$x", 3, 2), 2);
}

#[test]
fn test_changed_php_files_from_git_status() {
    let status =
        " M src/a.php\0?? new/b.php\0 D gone.php\0R  moved.php\0old.php\0A  readme.md\0AM c.php\0";
    assert_eq!(
        changed_php_files(Path::new("/p"), status),
        [
            PathBuf::from("/p/src/a.php"),
            PathBuf::from("/p/new/b.php"),
            PathBuf::from("/p/moved.php"),
            PathBuf::from("/p/c.php"),
        ]
    );
    assert_eq!(
        changed_php_files(Path::new("/p"), ""),
        Vec::<PathBuf>::new()
    );
}

#[gpui::test]
async fn test_run_limited_never_exceeds_the_limit(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let running = std::sync::Arc::new(AtomicUsize::new(0));
    let peak = std::sync::Arc::new(AtomicUsize::new(0));
    let finished = std::sync::Arc::new(AtomicUsize::new(0));
    let executor = cx.executor();
    let jobs: Vec<_> = (0..5)
        .map(|_| {
            let (running, peak, finished, executor) = (
                running.clone(),
                peak.clone(),
                finished.clone(),
                executor.clone(),
            );
            move || async move {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                executor.timer(std::time::Duration::from_millis(10)).await;
                running.fetch_sub(1, Ordering::SeqCst);
                finished.fetch_add(1, Ordering::SeqCst);
            }
        })
        .collect();
    run_limited(jobs, 2).await;
    assert_eq!(finished.load(Ordering::SeqCst), 5);
    assert_eq!(peak.load(Ordering::SeqCst), 2);
}

/// Saves a PHP file against a project whose `phpcs` is a script, with a stub `php`
/// on PATH, and checks the finding reaches the buffer as a diagnostic.
#[gpui::test]
async fn test_saving_a_php_file_shows_phpcs_findings(cx: &mut TestAppContext) {
    assert_eq!(
        saved_php_diagnostics(cx, serde_json::json!({})).await,
        (
            vec![(text::Point::new(1, 0), "Missing doc comment".to_string())],
            true
        )
    );
}

#[gpui::test]
async fn test_switched_off_analyzers_and_saving_show_nothing(cx: &mut TestAppContext) {
    // Switched off: its old findings are cleared.
    assert_eq!(
        saved_php_diagnostics(cx, serde_json::json!({ "phpcs": false })).await,
        (Vec::new(), false)
    );
    // Not run at all: the old findings stay.
    assert_eq!(
        saved_php_diagnostics(cx, serde_json::json!({ "run_on_save": false })).await,
        (vec![(text::Point::new(0, 0), "stale".to_string())], false)
    );
}

async fn saved_php_diagnostics(
    cx: &mut TestAppContext,
    inspections: serde_json::Value,
) -> (Vec<(text::Point, String)>, bool) {
    let root = tempfile::tempdir().unwrap();
    let root_path = root.path().to_str().unwrap().to_string();
    let bin = root.path().join("vendor/bin");
    fs::create_dir_all(&bin).unwrap();
    let report = r#"{"totals":{"errors":1,"warnings":0,"fixable":0},"files":{"ROOT/a.php":{"errors":1,"warnings":0,"messages":[{"message":"Missing doc comment","source":"Squiz.Commenting.FunctionComment.Missing","severity":5,"fixable":false,"type":"ERROR","line":2,"column":1}]}}}"#
        .replace(
            "ROOT",
            fs::canonicalize(root.path()).unwrap().to_str().unwrap(),
        );
    let phpcs = bin.join("phpcs");
    // Leaves a marker, so a test can tell "not run" from "ran and found nothing".
    let marker = made_scratch_dir(root.path()).join("phpcs-ran");
    fs::write(
        &phpcs,
        format!(
            "#!/bin/sh\n: > '{}'\necho '{report}'\nexit 2\n",
            marker.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&phpcs, fs::Permissions::from_mode(0o755)).unwrap();
    let path_dir = tempfile::tempdir().unwrap();
    let stub_php = path_dir.path().join("php");
    fs::write(&stub_php, "#!/bin/sh\necho 'PHP 8.3.0 (cli)'\n").unwrap();
    fs::set_permissions(&stub_php, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(root.path().join("a.php"), "<?php\nfunction foo() {}\n").unwrap();

    cx.update(|cx| {
        let mut settings = settings::SettingsStore::test(cx);
        settings
            .set_user_settings(
                &serde_json::json!({ "zenith": { "inspections": inspections } }).to_string(),
                cx,
            )
            .unwrap();
        cx.set_global(settings);
        cx.set_global(ToolEnvironment {
            php_candidates: vec![stub_php.clone()],
            path_dirs: Vec::new(),
        });
    });
    let fake = project::FakeFs::new(cx.executor());
    fake.insert_tree(
        &root_path,
        serde_json::json!({ "a.php": "<?php\nfunction foo() {}\n" }),
    )
    .await;
    let project = Project::test(fake, [Path::new(&root_path)], cx).await;
    let buffer = project
        .update(cx, |project, cx| {
            project.open_local_buffer(root.path().join("a.php"), cx)
        })
        .await
        .unwrap();
    // A finding from an earlier run, which this run must replace or clear.
    project.update(cx, |project, cx| {
        project.lsp_store().update(cx, |lsp_store, cx| {
            let stale = Problem {
                path: root.path().join("a.php"),
                line: 1,
                column: 1,
                severity: Severity::Error,
                end_column: None,
                message: "stale".into(),
                rule: None,
            };
            push_diagnostics(
                lsp_store,
                Analyzer::Phpcs,
                &root.path().join("a.php"),
                &[stale],
                cx,
            )
            .unwrap();
        })
    });
    cx.executor().allow_parking();
    cx.update(|cx| {
        on_buffer_event(
            &project,
            &buffer,
            &BufferEvent::Saved,
            gpui::WeakEntity::new_invalid(),
            cx,
        )
    });
    let read = |cx: &mut TestAppContext| {
        buffer.read_with(cx, |buffer, _| {
            let snapshot = buffer.snapshot();
            snapshot
                .diagnostics_in_range::<_, text::Point>(0..snapshot.len(), false)
                .map(|entry| (entry.range.start, entry.diagnostic.message.to_string()))
                .collect::<Vec<_>>()
        })
    };
    // The run spawns real processes; wait until it has finished.
    for _ in 0..250 {
        cx.run_until_parked();
        let idle = cx.update(|cx| {
            cx.try_global::<Running>()
                .is_none_or(|running| running.tasks.is_empty())
        });
        if idle {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    (read(cx), marker.exists())
}

fn settings_from(json: serde_json::Value) -> InspectionSettings {
    let content: SettingsContent =
        serde_json::from_value(serde_json::json!({ "zenith": { "inspections": json } })).unwrap();
    InspectionSettings::from_settings(&content)
}

#[test]
fn test_inspection_settings_defaults_and_overrides() {
    let defaults = InspectionSettings::from_settings(&SettingsContent::default());
    assert_eq!(
        defaults,
        InspectionSettings {
            enabled: true,
            phpcs: true,
            phpstan: true,
            run_on_save: true,
            max_parallel: 2
        }
    );
    assert_eq!(defaults.analyzers(), [Analyzer::Phpcs, Analyzer::Phpstan]);

    let custom = settings_from(
        serde_json::json!({ "phpcs": false, "run_on_save": false, "max_parallel": 5 }),
    );
    assert_eq!(custom.analyzers(), [Analyzer::Phpstan]);
    assert!(!custom.run_on_save);
    assert_eq!(custom.max_parallel, 5);

    // Zero would never start a job.
    assert_eq!(
        settings_from(serde_json::json!({ "max_parallel": 0 })).max_parallel,
        1
    );
    assert!(
        settings_from(serde_json::json!({ "phpcs": false, "phpstan": false }))
            .analyzers()
            .is_empty()
    );
}

#[test]
fn test_default_settings_file_matches_the_built_in_defaults() {
    let defaults: SettingsContent =
        settings::parse_json_with_comments(&settings::default_settings()).unwrap();
    assert_eq!(
        InspectionSettings::from_settings(&defaults),
        InspectionSettings::from_settings(&SettingsContent::default())
    );
    assert!(defaults.zenith.unwrap().inspections.is_some());
}

#[test]
fn test_phpcbf_exit_codes() {
    assert_eq!(fix_outcome(Some(0)).unwrap(), FixOutcome::Nothing);
    assert_eq!(fix_outcome(Some(1)).unwrap(), FixOutcome::Fixed);
    assert_eq!(fix_outcome(Some(2)).unwrap(), FixOutcome::FixedSome);
    assert!(fix_outcome(Some(3)).is_err());
    assert!(fix_outcome(None).is_err());
}

#[gpui::test]
async fn test_run_fix_rewrites_the_file_through_the_project_phpcbf(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("vendor/bin");
    fs::create_dir_all(&bin).unwrap();
    let phpcbf = bin.join("phpcbf");
    // Rewrites the file it is given (the last argument) and exits 1, as phpcbf does.
    fs::write(
        &phpcbf,
        "#!/bin/sh\nfor last; do :; done\nprintf 'fixed\\n%s\\n' \"$*\" > \"$last\"\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(&phpcbf, fs::Permissions::from_mode(0o755)).unwrap();
    let file = root.path().join("a.php");
    fs::write(&file, "broken\n").unwrap();
    cx.executor().allow_parking();
    let (root_path, file_path) = (root.path().to_path_buf(), file.clone());
    let outcome = cx
        .background_spawn(async move {
            run_fix(&root_path, &file_path, Path::new("/no/php"), None, &[]).await
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(outcome, FixOutcome::Fixed);
    let fixed = fs::read_to_string(&file).unwrap();
    let args = fixed.strip_prefix("fixed\n").unwrap();
    assert!(args.contains("--standard=PSR12"), "{args}");
    let other = tempfile::tempdir().unwrap();
    let (path, file) = (other.path().to_path_buf(), file.clone());
    assert!(
        cx.background_spawn(async move {
            run_fix(&path, &file, Path::new("/no/php"), None, &[])
                .await
                .is_none()
        })
        .await
    );
}

#[gpui::test]
async fn test_run_fix_names_the_root_ruleset_and_never_a_parent_one(cx: &mut TestAppContext) {
    let top = tempfile::tempdir().unwrap();
    let root = top.path().join("project");
    let bin = root.join("vendor/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(top.path().join("phpcs.xml"), "<ruleset/>").unwrap();
    let phpcbf = bin.join("phpcbf");
    fs::write(
        &phpcbf,
        "#!/bin/sh\nfor last; do :; done\necho \"$@\" > \"$last\"\nexit 0\n",
    )
    .unwrap();
    fs::set_permissions(&phpcbf, fs::Permissions::from_mode(0o755)).unwrap();
    let file = root.join("a.php");
    fs::write(&file, "<?php\n").unwrap();
    cx.executor().allow_parking();
    let fix = |cx: &mut TestAppContext| {
        let (root, file) = (root.clone(), file.clone());
        cx.background_spawn(
            async move { run_fix(&root, &file, Path::new("/no/php"), None, &[]).await },
        )
    };
    fix(cx).await.unwrap().unwrap();
    let args = fs::read_to_string(&file).unwrap();
    assert!(args.contains("--standard=PSR12"), "{args}");
    assert!(!args.contains("phpcs.xml"), "{args}");
    fs::write(root.join("phpcs.xml"), "<ruleset/>").unwrap();
    fix(cx).await.unwrap().unwrap();
    let args = fs::read_to_string(&file).unwrap();
    assert!(
        args.split_whitespace()
            .any(|arg| arg == "--standard=phpcs.xml"),
        "{args}"
    );
}

#[gpui::test]
async fn test_endless_project_files_are_not_read_whole(cx: &mut TestAppContext) {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    // A ruleset and the file itself are both symlinks to an endless source.
    symlink("/dev/zero", root.path().join("phpcs.xml")).unwrap();
    assert_eq!(ruleset_tab_width(root.path()), PHPCS_TAB_WIDTH);
    // A ruleset past the size limit is not read to its end.
    fs::remove_file(root.path().join("phpcs.xml")).unwrap();
    let padding = " ".repeat(1024 * 1024);
    fs::write(
        root.path().join("phpcs.xml"),
        format!("<ruleset>{padding}<arg name=\"tab-width\" value=\"2\"/></ruleset>"),
    )
    .unwrap();
    assert_eq!(ruleset_tab_width(root.path()), PHPCS_TAB_WIDTH);
    let bin = root.path().join("vendor/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(
        bin.join("phpcs"),
        "#!/bin/sh\necho '{\"totals\":{\"errors\":0,\"warnings\":0,\"fixable\":0},\"files\":{}}'\n",
    )
    .unwrap();
    fs::set_permissions(bin.join("phpcs"), fs::Permissions::from_mode(0o755)).unwrap();
    let file = root.path().join("endless.php");
    symlink("/dev/zero", &file).unwrap();
    cx.executor().allow_parking();
    let root_path = root.path().to_path_buf();
    let problems = cx
        .background_spawn(async move {
            run(
                Analyzer::Phpcs,
                &root_path,
                &file,
                Path::new("/no/php"),
                None,
                &[],
            )
            .await
        })
        .await;
    assert!(problems.is_some_and(|result| result.is_ok_and(|problems| problems.is_empty())));
}

#[gpui::test]
async fn test_ruleset_goes_by_file_name_when_the_root_has_a_comma(cx: &mut TestAppContext) {
    // PHPCS splits `--standard` at commas, so the root's own path must not be in it.
    let top = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(top.path()).unwrap().join("acme,inc");
    fs::create_dir_all(root.join("vendor/bin")).unwrap();
    fs::write(root.join("phpcs.xml"), "<ruleset/>").unwrap();
    for tool in ["phpcs", "phpcbf"] {
        let path = root.join("vendor/bin").join(tool);
        fs::write(
            &path,
            format!(
                "#!/bin/sh\necho \"$@\" > \"$TMPDIR/{tool}.args\"\npwd > \"$TMPDIR/{tool}.cwd\"\necho '{{\"totals\":{{\"errors\":0,\"warnings\":0,\"fixable\":0}},\"files\":{{}}}}'\nexit 0\n"
            ),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let file = root.join("a.php");
    fs::write(&file, "<?php\n").unwrap();
    cx.executor().allow_parking();
    let scratch = tool_process::scratch_dir(&root);
    let (r, f) = (root.clone(), file.clone());
    cx.background_spawn(async move {
        run(Analyzer::Phpcs, &r, &f, Path::new("/no/php"), None, &[]).await;
        run_fix(&r, &f, Path::new("/no/php"), None, &[]).await;
    })
    .await;
    for tool in ["phpcs", "phpcbf"] {
        let args = fs::read_to_string(scratch.join(format!("{tool}.args"))).unwrap();
        let standards: Vec<_> = args
            .split_whitespace()
            .filter(|arg| arg.starts_with("--standard"))
            .collect();
        assert_eq!(standards, ["--standard=phpcs.xml"], "{tool}: {args}");
        let cwd = fs::read_to_string(scratch.join(format!("{tool}.cwd"))).unwrap();
        assert_eq!(Path::new(cwd.trim()), root, "{tool}");
    }
}

#[test]
fn test_char_column_counts_utf16() {
    // PHPCS counts the emoji as one column; the editor's UTF-16 column counts two.
    assert_eq!(char_column("\u{1F600}x", 2, 4), 3);
    assert_eq!(char_column("\u{e9}x", 2, 4), 2);
}

#[test]
fn test_phpstan_top_level_errors() {
    let alone =
        r#"{"totals":{"errors":1,"file_errors":0},"files":[],"errors":["Invalid configuration"]}"#;
    let error = parse_phpstan(alone).unwrap_err();
    assert_eq!(error.to_string(), "Invalid configuration");
    let beside = r#"{"totals":{"errors":1,"file_errors":1},"files":{"/p/a.php":{"errors":1,"messages":[{"message":"Bad","line":3,"ignorable":true}]}},"errors":["Ignored error pattern #x# was not matched"]}"#;
    let problems = parse_phpstan(beside).unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].message, "Bad");
    let not_text =
        r#"{"totals":{"errors":1,"file_errors":0},"files":[],"errors":[{"message":"x"}]}"#;
    assert_eq!(
        parse_phpstan(not_text).unwrap_err().to_string(),
        r#"{"message":"x"}"#
    );
}

#[test]
fn test_phpcs_ruleset_in_a_parent_folder_is_not_used() {
    let top = tempfile::tempdir().unwrap();
    fs::write(
        top.path().join("phpcs.xml"),
        r#"<ruleset><arg name="tab-width" value="2"/></ruleset>"#,
    )
    .unwrap();
    let project = top.path().join("wp-content/plugins/demo");
    fs::create_dir_all(&project).unwrap();
    assert_eq!(find_phpcs_ruleset(&project), None);
    // The default standard is named, which also stops PHPCS climbing to the parent.
    assert_eq!(
        phpcs_standard(&project, ProjectKind::WordPress),
        OsString::from("--standard=WordPress")
    );
    assert_eq!(ruleset_tab_width(&project), PHPCS_TAB_WIDTH);
    // The root's own ruleset is used.
    fs::write(
        project.join(".phpcs.xml"),
        r#"<ruleset><arg name="tab-width" value="3"/></ruleset>"#,
    )
    .unwrap();
    assert_eq!(
        find_phpcs_ruleset(&project),
        Some(project.join(".phpcs.xml"))
    );
    assert_eq!(ruleset_tab_width(&project), 3);
}

#[test]
fn test_changed_files_in_a_repo_subfolder() {
    let repo = tempfile::tempdir().unwrap();
    let project = repo.path().join("plugin");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::create_dir_all(repo.path().join("other")).unwrap();
    fs::write(project.join("src/a.php"), "<?php").unwrap();
    fs::write(repo.path().join("other/b.php"), "<?php").unwrap();
    // Git prints the resolved toplevel (/private/var on macOS), paths from there.
    let toplevel = fs::canonicalize(repo.path()).unwrap();
    let status = " M plugin/src/a.php\0 M other/b.php\0";
    assert_eq!(
        changed_php_files_in(&project, &toplevel, status),
        [project.join("src/a.php")]
    );
}

#[test]
fn test_single_file_runs_in_its_folder() {
    assert_eq!(
        working_folder(Path::new("/x/a.php"), true),
        PathBuf::from("/x")
    );
    assert_eq!(
        working_folder(Path::new("/x/project"), false),
        PathBuf::from("/x/project")
    );
}

#[test]
fn test_failures_show_once_until_a_run_works() {
    let mut shown = std::collections::HashSet::new();
    let failure = || vec!["phpcs: bad ruleset".to_string()];
    assert_eq!(unseen_errors(&mut shown, failure()), failure());
    assert_eq!(unseen_errors(&mut shown, failure()), Vec::<String>::new());
    forget(&mut shown, "phpstan");
    assert_eq!(unseen_errors(&mut shown, failure()), Vec::<String>::new());
    forget(&mut shown, "phpcs");
    assert_eq!(unseen_errors(&mut shown, failure()), failure());
}

#[gpui::test]
async fn test_folder_php_files_skip_other_folders_and_ignored(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = settings::SettingsStore::test(cx);
        cx.set_global(settings);
    });
    let fake = project::FakeFs::new(cx.executor());
    fake.insert_tree(
        "/project",
        serde_json::json!({
            ".git": {},
            ".gitignore": "vendor/\n*.cache.php\n",
            "src": {
                "a.php": "<?php",
                "routes.cache.php": "<?php",
                "notes.txt": "",
                "sub": { "b.php": "<?php" },
            },
            "src-other": { "c.php": "<?php" },
            "vendor": { "d.php": "<?php" },
        }),
    )
    .await;
    let project = Project::test(fake, [Path::new("/project")], cx).await;
    cx.run_until_parked();
    let worktree_id = project.read_with(cx, |project, cx| {
        project.worktrees(cx).next().unwrap().read(cx).id()
    });
    let paths = |path: &str, cx: &mut TestAppContext| {
        let folder = ProjectPath {
            worktree_id,
            path: util::rel_path::rel_path(path).into(),
        };
        cx.update(|cx| folder_php_files(&project, &folder, cx))
            .into_iter()
            .map(|(_, path)| path)
            .collect::<Vec<_>>()
    };
    let files = (paths("src", cx), paths("", cx));
    assert_eq!(
        files.0,
        [
            PathBuf::from("/project/src/a.php"),
            PathBuf::from("/project/src/sub/b.php")
        ]
    );
    assert_eq!(
        files.1,
        [
            PathBuf::from("/project/src/a.php"),
            PathBuf::from("/project/src/sub/b.php"),
            PathBuf::from("/project/src-other/c.php")
        ]
    );
}

fn suppressed(
    analyzer: Analyzer,
    text: &str,
    row: u32,
    column: u32,
    rule: Option<&str>,
) -> Option<String> {
    suppression_edit(analyzer, text, row, column, rule).map(|(range, comment)| {
        let mut text = text.to_string();
        text.replace_range(range, &comment);
        text
    })
}

#[test]
fn test_suppress_comment_goes_on_the_line_above_with_its_indent() {
    let text = "<?php\nfunction f() {\n\techo $x;\n}\n";
    assert_eq!(
        suppressed(
            Analyzer::Phpcs,
            text,
            2,
            1,
            Some("WordPress.Security.EscapeOutput.OutputNotEscaped")
        )
        .unwrap(),
        "<?php\nfunction f() {\n\t// phpcs:ignore WordPress.Security.EscapeOutput.OutputNotEscaped\n\techo $x;\n}\n"
    );
    assert_eq!(
        suppressed(Analyzer::Phpstan, text, 2, 0, Some("variable.undefined")).unwrap(),
        "<?php\nfunction f() {\n\t// @phpstan-ignore variable.undefined\n\techo $x;\n}\n"
    );
    assert_eq!(
        suppressed(Analyzer::Phpstan, text, 2, 0, None).unwrap(),
        "<?php\nfunction f() {\n\t// @phpstan-ignore-next-line\n\techo $x;\n}\n"
    );
    assert_eq!(
        suppressed(Analyzer::Phpcs, text, 2, 0, None).unwrap(),
        "<?php\nfunction f() {\n\t// phpcs:ignore\n\techo $x;\n}\n"
    );
}

#[test]
fn test_suppress_adds_to_an_ignore_comment_above() {
    let text = "<?php\n  // phpcs:ignore A.B.C\n  echo $x;\n";
    assert_eq!(
        suppressed(Analyzer::Phpcs, text, 2, 2, Some("D.E.F")).unwrap(),
        "<?php\n  // phpcs:ignore A.B.C, D.E.F\n  echo $x;\n"
    );
    // Rules go before a reason.
    let text = "<?php\n// phpcs:ignore A.B.C -- legacy\necho $x;\n";
    assert_eq!(
        suppressed(Analyzer::Phpcs, text, 2, 0, Some("D.E.F")).unwrap(),
        "<?php\n// phpcs:ignore A.B.C, D.E.F -- legacy\necho $x;\n"
    );
    let text = "<?php\n// @phpstan-ignore a.b (old code)\nfoo();\n";
    assert_eq!(
        suppressed(Analyzer::Phpstan, text, 2, 0, Some("c.d")).unwrap(),
        "<?php\n// @phpstan-ignore a.b, c.d (old code)\nfoo();\n"
    );
    // Already there: nothing to do.
    let text = "<?php\n// phpcs:ignore A.B.C, D.E.F\necho $x;\n";
    assert_eq!(
        suppression_edit(Analyzer::Phpcs, text, 2, 0, Some("D.E.F")),
        None
    );
    // Another tool's comment above is left alone.
    let text = "<?php\n// phpcs:ignore A.B.C\nfoo();\n";
    assert_eq!(
        suppressed(Analyzer::Phpstan, text, 2, 0, Some("c.d")).unwrap(),
        "<?php\n// phpcs:ignore A.B.C\n// @phpstan-ignore c.d\nfoo();\n"
    );
}

#[test]
fn test_suppress_in_templates_stays_inside_the_php_block() {
    let text = "<ul>\n  <li><?php echo $title; ?></li>\n</ul>\n";
    assert_eq!(
        suppressed(Analyzer::Phpcs, text, 1, 17, Some("X.Y")).unwrap(),
        "<ul>\n  <li><?php echo $title; // phpcs:ignore X.Y ?></li>\n</ul>\n"
    );
    // Two blocks: the one holding the finding.
    let text = "<?= $a ?> and <?= $b ?>\n";
    assert_eq!(
        suppressed(Analyzer::Phpcs, text, 0, 18, Some("X.Y")).unwrap(),
        "<?= $a ?> and <?= $b // phpcs:ignore X.Y ?>\n"
    );
    // PHPStan without an identifier needs the same-line form here.
    assert_eq!(
        suppressed(Analyzer::Phpstan, "<p><?= $a ?></p>\n", 0, 0, None).unwrap(),
        "<p><?= $a // @phpstan-ignore-line ?></p>\n"
    );
    // The block opens on this line and stays open: comment at the end.
    assert_eq!(
        suppressed(Analyzer::Phpcs, "<?php echo $a;  \n", 0, 6, Some("X.Y")).unwrap(),
        "<?php echo $a; // phpcs:ignore X.Y  \n"
    );
}

#[test]
fn test_no_suppress_inside_a_docblock() {
    let text = "<?php\n/**\n * Summary\n */\nfunction f() {}\n";
    assert_eq!(
        suppression_edit(Analyzer::Phpcs, text, 2, 3, Some("X.Y")),
        None
    );
    assert_eq!(
        suppression_edit(Analyzer::Phpcs, text, 9, 0, Some("X.Y")),
        None
    );
}

#[gpui::test]
async fn test_suppress_actions_for_findings_on_the_cursor_line(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = settings::SettingsStore::test(cx);
        cx.set_global(settings);
    });
    let fs = project::FakeFs::new(cx.executor());
    fs.insert_tree(
        "/project",
        serde_json::json!({ "a.php": "<?php\necho $a;\necho $b;\n" }),
    )
    .await;
    let project = Project::test(fs, [Path::new("/project")], cx).await;
    let buffer = project
        .update(cx, |project, cx| {
            project.open_local_buffer("/project/a.php", cx)
        })
        .await
        .unwrap();
    let problem = |line, rule: Option<&str>| Problem {
        path: PathBuf::from("/project/a.php"),
        line,
        column: 6,
        severity: Severity::Error,
        end_column: None,
        message: "m".into(),
        rule: rule.map(Into::into),
    };
    project.update(cx, |project, cx| {
        project.lsp_store().update(cx, |lsp_store, cx| {
            let path = PathBuf::from("/project/a.php");
            push_diagnostics(
                lsp_store,
                Analyzer::Phpcs,
                &path,
                &[problem(2, Some("A.B")), problem(3, Some("C.D"))],
                cx,
            )
            .unwrap();
            push_diagnostics(lsp_store, Analyzer::Phpstan, &path, &[problem(2, None)], cx).unwrap();
        })
    });
    cx.run_until_parked();

    let actions = cx.update(|cx| {
        let snapshot = buffer.read(cx).snapshot();
        let at = snapshot.anchor_before(text::Point::new(1, 2));
        SuppressProvider::actions(&buffer, at..at, cx)
    });
    let titles: Vec<_> = actions
        .iter()
        .map(|action| action.lsp_action.title().to_string())
        .collect();
    assert_eq!(
        titles,
        [
            "Suppress A.B for this line (PHPCS)",
            "Suppress PHPStan for this line"
        ]
    );

    // A line typed above after the menu opened: the comment still lands on the finding.
    buffer.update(cx, |buffer, cx| buffer.edit([(6..6, "// new\n")], None, cx));
    cx.update(|cx| SuppressProvider::apply(&buffer, &actions[0], true, cx))
        .unwrap();
    assert_eq!(
        buffer.read_with(cx, |buffer, _| buffer.text()),
        "<?php\n// new\n// phpcs:ignore A.B\necho $a;\necho $b;\n"
    );
}

#[gpui::test]
async fn test_project_php_files_cover_every_folder(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = settings::SettingsStore::test(cx);
        cx.set_global(settings);
    });
    let fake = project::FakeFs::new(cx.executor());
    fake.insert_tree(
        "/one",
        serde_json::json!({
            ".git": {},
            ".gitignore": "*.cache.php\n",
            "a.php": "<?php",
            "x.cache.php": "<?php",
            "src": { "b.php": "<?php", "c.js": "" },
        }),
    )
    .await;
    fake.insert_tree("/two", serde_json::json!({ "d.php": "<?php" }))
        .await;
    let project = Project::test(fake, [Path::new("/one"), Path::new("/two")], cx).await;
    cx.run_until_parked();
    let (files, untrusted) = cx.update(|cx| project_php_files(&project, cx));
    let mut paths: Vec<_> = files.into_iter().map(|(_, path)| path).collect();
    paths.sort();
    assert_eq!(
        paths,
        [
            PathBuf::from("/one/a.php"),
            PathBuf::from("/one/src/b.php"),
            PathBuf::from("/two/d.php"),
        ]
    );
    assert_eq!(untrusted, 0);
}

/// Opens `a.php` in a workspace with a fake project PHPCS, dispatches `action`
/// and waits for findings. `run_on_save` is off, so only the action can run it.
async fn dispatched_inspection(
    cx: &mut TestAppContext,
    action: Box<dyn gpui::Action>,
    enabled: bool,
) -> (Vec<(text::Point, String)>, bool) {
    let root = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(root.keep()).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    let bin = root.join("vendor/bin");
    fs::create_dir_all(&bin).unwrap();
    let report = r#"{"totals":{"errors":1,"warnings":0,"fixable":0},"files":{"ROOT/a.php":{"errors":1,"warnings":0,"messages":[{"message":"Missing doc comment","source":"Squiz.Commenting.FunctionComment.Missing","severity":5,"fixable":false,"type":"ERROR","line":2,"column":1}]}}}"#
        .replace("ROOT", &root_path);
    let marker = made_scratch_dir(&root).join("phpcs-ran");
    fs::write(
        bin.join("phpcs"),
        format!(
            "#!/bin/sh\n: > '{}'\necho '{report}'\nexit 2\n",
            marker.display()
        ),
    )
    .unwrap();
    fs::set_permissions(bin.join("phpcs"), fs::Permissions::from_mode(0o755)).unwrap();
    let stub_php = root.join("php-stub");
    fs::write(&stub_php, "#!/bin/sh\necho 'PHP 8.3.0 (cli)'\n").unwrap();
    fs::set_permissions(&stub_php, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(root.join("a.php"), "<?php\nfunction foo() {}\n").unwrap();

    use gpui::BorrowAppContext as _;
    let app_state = cx.update(|cx| {
        let app_state = workspace::AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
        // Before `init`, which reads `enabled`.
        cx.update_global::<settings::SettingsStore, _>(|store, cx| {
            store
                .set_user_settings(
                    &serde_json::json!({ "zenith": { "inspections": { "enabled": enabled, "run_on_save": false, "phpstan": false } } })
                        .to_string(),
                    cx,
                )
                .unwrap();
        });
        init(cx);
        cx.set_global(ToolEnvironment {
            php_candidates: vec![stub_php.clone()],
            path_dirs: Vec::new(),
        });
        app_state
    });
    app_state
        .fs
        .as_fake()
        .insert_tree(
            &root_path,
            serde_json::json!({ "a.php": "<?php\nfunction foo() {}\n" }),
        )
        .await;
    let project = Project::test(app_state.fs.clone(), [Path::new(&root_path)], cx).await;
    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
    let item = workspace
        .update_in(cx, |workspace, window, cx| {
            workspace.open_abs_path(
                root.join("a.php"),
                workspace::OpenOptions::default(),
                window,
                cx,
            )
        })
        .await
        .unwrap();
    let editor = item.downcast::<editor::Editor>().unwrap();
    cx.run_until_parked();

    cx.executor().allow_parking();
    cx.update(|window, cx| window.dispatch_action(action, cx));
    let read = |cx: &mut gpui::VisualTestContext| {
        editor.read_with(cx, |editor, cx| {
            let buffer = editor.buffer().read(cx).as_singleton().unwrap();
            let snapshot = buffer.read(cx).snapshot();
            snapshot
                .diagnostics_in_range::<_, text::Point>(0..snapshot.len(), false)
                .map(|entry| (entry.range.start, entry.diagnostic.message.to_string()))
                .collect::<Vec<_>>()
        })
    };
    // Real processes run; wait for the finding (or give up after ~5 s).
    for _ in 0..250 {
        cx.run_until_parked();
        if !read(cx).is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let result = (read(cx), marker.exists());
    fs::remove_dir_all(&root).ok();
    result
}

#[gpui::test]
async fn test_inspect_current_file_action(cx: &mut TestAppContext) {
    assert_eq!(
        dispatched_inspection(cx, Box::new(InspectCurrentFile), true).await,
        (
            vec![(text::Point::new(1, 0), "Missing doc comment".to_string())],
            true
        )
    );
}

#[gpui::test]
async fn test_inspect_project_action(cx: &mut TestAppContext) {
    assert_eq!(
        dispatched_inspection(cx, Box::new(InspectProject), true).await,
        (
            vec![(text::Point::new(1, 0), "Missing doc comment".to_string())],
            true
        )
    );
}

#[gpui::test]
async fn test_inspections_off_register_no_actions(cx: &mut TestAppContext) {
    assert_eq!(
        dispatched_inspection(cx, Box::new(InspectCurrentFile), false).await,
        (Vec::new(), false)
    );
}

// "New since branch" (B2). A real git repo holds `a.php` on `main`; branch `feat`
// changes line 4 and leaves an uncommitted line 5, and adds `b.php`. The fake
// PHPCS reports lines 2 (old) and 4 (new) of `a.php` and logs the file it is
// asked about. A clean filter on `*.php` touches `git_marker` whenever plain git
// reads a PHP file; `git_ran` tells whether the app started git.
const BASE_PHP: &str = "<?php\nfunction one() {}\nfunction two() {}\nfunction three() {}\n";

struct BranchEnv {
    root: PathBuf,
    project: Entity<Project>,
    worktree_id: WorktreeId,
    git_marker: PathBuf,
    phpcs_log: PathBuf,
}

/// Whether the app started git in the project. Its filter must never leave its marker on macOS.
fn git_ran(env: &BranchEnv) -> bool {
    assert!(!(cfg!(target_os = "macos") && env.git_marker.exists()));
    since_branch::GIT_RAN.lock().unwrap().contains(&env.root)
}

#[allow(clippy::disallowed_methods, reason = "blocking git in a test helper")]
fn test_git(root: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// `repo`: the folder is a git repository (real, and a fake one for the project
/// so it finds a default branch). `trusted`: the worktree is trusted.
async fn branch_env(cx: &mut TestAppContext, repo: bool, trusted: bool) -> BranchEnv {
    let root = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(root.keep()).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    let git_marker = root.join("git-ran");
    let phpcs_log = made_scratch_dir(&root).join("phpcs-log");
    let bin = root.join("vendor/bin");
    fs::create_dir_all(&bin).unwrap();
    let report = r#"{"totals":{"errors":2,"warnings":0,"fixable":0},"files":{"ROOT/a.php":{"errors":2,"warnings":0,"messages":[{"message":"old","source":"S.Old","severity":5,"fixable":false,"type":"ERROR","line":2,"column":1},{"message":"new","source":"S.New","severity":5,"fixable":false,"type":"ERROR","line":4,"column":1}]}}}"#
        .replace("ROOT", &root_path);
    fs::write(
        bin.join("phpcs"),
        format!(
            "#!/bin/sh\nfor last; do :; done\necho \"$last\" >> '{}'\necho '{report}'\nexit 2\n",
            phpcs_log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(bin.join("phpcs"), fs::Permissions::from_mode(0o755)).unwrap();
    let stub_php = root.join("php-stub");
    fs::write(&stub_php, "#!/bin/sh\necho 'PHP 8.3.0 (cli)'\n").unwrap();
    fs::set_permissions(&stub_php, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(root.join("a.php"), BASE_PHP).unwrap();
    if repo {
        test_git(&root, &["init", "-q", "-b", "main"]);
        fs::write(root.join(".gitattributes"), "*.php filter=probe\n").unwrap();
        test_git(&root, &["add", "."]);
        test_git(&root, &["commit", "-qm", "base"]);
        test_git(&root, &["checkout", "-qb", "feat"]);
        fs::write(
            root.join("a.php"),
            BASE_PHP.replace("three()", "three( $a )"),
        )
        .unwrap();
        fs::write(root.join("b.php"), "<?php\nfunction b() {}\n").unwrap();
        test_git(&root, &["add", "."]);
        test_git(&root, &["commit", "-qm", "work"]);
        // Uncommitted, so git has to read the file (and run the filter) to diff it.
        let mut text = fs::read_to_string(root.join("a.php")).unwrap();
        text.push_str("function four() {}\n");
        fs::write(root.join("a.php"), text).unwrap();
        test_git(
            &root,
            &[
                "config",
                "filter.probe.clean",
                &format!("touch {}; cat", git_marker.display()),
            ],
        );
    }

    use gpui::BorrowAppContext as _;
    let app_state = cx.update(|cx| {
        cx.set_global(db::AppDatabase::test_new());
        let app_state = workspace::AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
        init(cx);
        if !trusted {
            project::trusted_worktrees::init(Default::default(), cx);
        }
        cx.update_global::<settings::SettingsStore, _>(|store, cx| {
            store
                .set_user_settings(
                    &serde_json::json!({ "zenith": { "inspections": { "run_on_save": false, "phpstan": false } } })
                        .to_string(),
                    cx,
                )
                .unwrap();
        });
        cx.set_global(ToolEnvironment {
            php_candidates: vec![stub_php.clone()],
            path_dirs: Vec::new(),
        });
        app_state
    });
    let fake = app_state.fs.as_fake();
    let mut tree = serde_json::json!({ "a.php": BASE_PHP, "b.php": "<?php\n" });
    if repo {
        tree["vendor"] = serde_json::json!({});
        tree[".git"] = serde_json::json!({});
    }
    fake.insert_tree(&root_path, tree).await;
    if repo {
        fake.with_git_state(&root.join(".git"), false, |state| {
            state.default_branch_ref = Some("refs/heads/main".into());
        })
        .unwrap();
    }
    let project = if trusted {
        Project::test(app_state.fs.clone(), [Path::new(&root_path)], cx).await
    } else {
        Project::test_with_worktree_trust(app_state.fs.clone(), [Path::new(&root_path)], cx).await
    };
    cx.run_until_parked();
    let worktree_id = project.read_with(cx, |project, cx| {
        project.worktrees(cx).next().unwrap().read(cx).id()
    });
    BranchEnv {
        root,
        project,
        worktree_id,
        git_marker,
        phpcs_log,
    }
}

fn diagnostic_rows(buffer: &Entity<Buffer>, cx: &impl gpui::AppContext) -> Vec<u32> {
    buffer.read_with(cx, |buffer, _| {
        let snapshot = buffer.snapshot();
        let mut rows: Vec<u32> = snapshot
            .diagnostics_in_range::<_, text::Point>(0..snapshot.len(), false)
            .map(|entry| entry.range.start.row)
            .collect();
        rows.sort();
        rows
    })
}

/// Inspects `a.php`; the rows of its findings afterwards, the errors and the notes shown.
async fn inspect_a(
    cx: &mut TestAppContext,
    env: &BranchEnv,
) -> (Vec<u32>, Vec<String>, Vec<String>) {
    let buffer = env
        .project
        .update(cx, |project, cx| {
            project.open_local_buffer(env.root.join("a.php"), cx)
        })
        .await
        .unwrap();
    cx.executor().allow_parking();
    let report = cx
        .update(|cx| inspect_path(&env.project, env.worktree_id, env.root.join("a.php"), cx))
        .await;
    cx.run_until_parked();
    (diagnostic_rows(&buffer, cx), report.errors, report.notes)
}

fn switch(env: &BranchEnv, on: bool, cx: &mut TestAppContext) {
    cx.update(|cx| new_since_branch::set_on(&env.root, on, cx));
}

#[gpui::test]
async fn test_new_since_branch_shows_only_findings_on_new_lines(cx: &mut TestAppContext) {
    let env = branch_env(cx, true, true).await;
    switch(&env, true, cx);
    // Line 2 (row 1) is old, line 4 (row 3) was changed on the branch.
    assert_eq!(inspect_a(cx, &env).await, (vec![3], Vec::new(), Vec::new()));
    // Control for the untrusted test: here git really read the file.
    assert!(git_ran(&env));
}

#[gpui::test]
async fn test_new_since_branch_off_shows_all_findings(cx: &mut TestAppContext) {
    let env = branch_env(cx, true, true).await;
    assert_eq!(
        inspect_a(cx, &env).await,
        (vec![1, 3], Vec::new(), Vec::new())
    );
    assert!(!git_ran(&env));
}

#[gpui::test]
async fn test_new_since_branch_without_a_repository_shows_all_with_a_message(
    cx: &mut TestAppContext,
) {
    let env = branch_env(cx, false, true).await;
    switch(&env, true, cx);
    let (rows, errors, notes) = inspect_a(cx, &env).await;
    assert_eq!(rows, vec![1, 3]);
    // A notice, not a failure: it must not be shown as "PHP inspections failed".
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(
        notes,
        ["New since branch: No git repository was found. Showing all findings."]
    );
}

#[gpui::test]
async fn test_new_since_branch_never_runs_git_in_an_untrusted_project(cx: &mut TestAppContext) {
    let env = branch_env(cx, true, false).await;
    switch(&env, true, cx);
    // Nothing is inspected, so there is no base and no git.
    assert_eq!(
        inspect_a(cx, &env).await,
        (Vec::new(), Vec::new(), Vec::new())
    );
    let base = cx
        .update(|cx| new_since_branch::base_branch(&env.project, env.worktree_id, cx))
        .await;
    assert_eq!(base, Err("The project is not trusted.".to_string()));
    assert!(!git_ran(&env));
    // Once trusted, the same project does get a base and git runs.
    cx.update(|cx| {
        let trusted_worktrees =
            project::trusted_worktrees::TrustedWorktrees::try_get_global(cx).expect("trust store");
        let worktree_store = env.project.read(cx).worktree_store();
        trusted_worktrees.update(cx, |store, cx| {
            store.trust(
                &worktree_store,
                [project::trusted_worktrees::PathTrust::Worktree(
                    env.worktree_id,
                )]
                .into_iter()
                .collect(),
                cx,
            )
        });
    });
    let base = cx
        .update(|cx| new_since_branch::base_branch(&env.project, env.worktree_id, cx))
        .await;
    assert_eq!(base, Ok("main".to_string()));
    assert_eq!(inspect_a(cx, &env).await, (vec![3], Vec::new(), Vec::new()));
    assert!(git_ran(&env));
}

#[gpui::test]
async fn test_new_since_branch_switch_persists_across_a_fresh_cache(cx: &mut TestAppContext) {
    let env = branch_env(cx, false, true).await;
    let other = env.root.join("other");
    assert!(!cx.update(|cx| new_since_branch::is_on(&env.root, cx)));
    switch(&env, true, cx);
    cx.executor().allow_parking();
    let key = env.root.to_string_lossy().into_owned();
    for _ in 0..250 {
        cx.run_until_parked();
        let stored = cx.update(|cx| {
            db::kvp::KeyValueStore::global(cx)
                .scoped("zenith_inspections")
                .read(&key)
                .unwrap()
        });
        if stored.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    cx.update(|cx| {
        cx.remove_global::<new_since_branch::NewSinceBranch>();
        assert!(new_since_branch::is_on(&env.root, cx));
        assert!(!new_since_branch::is_on(&other, cx));
    });
}

#[test]
fn test_keep_new_filters_by_line() {
    let problem = |line| Problem {
        path: PathBuf::from("/a.php"),
        line,
        column: 1,
        severity: Severity::Error,
        end_column: None,
        message: String::new(),
        rule: None,
    };
    let problems = vec![problem(1), problem(3), problem(4)];
    let ranges = since_branch::NewLines::Ranges(vec![3..4]);
    assert_eq!(
        new_since_branch::keep_new(problems.clone(), &ranges),
        [problem(3)]
    );
    assert_eq!(
        new_since_branch::keep_new(problems.clone(), &since_branch::NewLines::All),
        problems
    );
}

/// Files the fake PHPCS was asked about after dispatching `InspectChangedFiles`,
/// and how many base lookups that took.
async fn files_inspected_after(
    cx: &mut TestAppContext,
    on: bool,
    wait_for: usize,
) -> (Vec<String>, usize) {
    let env = branch_env(cx, true, true).await;
    switch(&env, on, cx);
    let (_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(env.project.clone(), window, cx)
    });
    cx.executor().allow_parking();
    cx.update(|window, cx| window.dispatch_action(Box::new(InspectChangedFiles), cx));
    let read = || {
        let mut names: Vec<String> = fs::read_to_string(&env.phpcs_log)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| Some(Path::new(line).file_name()?.to_string_lossy().into_owned()))
            .collect();
        names.sort();
        names
    };
    // Real processes run: wait for the expected files, then a little longer so a
    // wrongly listed one would show up too.
    for _ in 0..250 {
        cx.run_until_parked();
        if read().len() >= wait_for {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    for _ in 0..15 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let lookups = cx.update(|_, cx| {
        cx.try_global::<new_since_branch::BaseLookups>()
            .map_or(0, |lookups| lookups.0)
    });
    (read(), lookups)
}

#[gpui::test]
async fn test_changed_files_with_new_since_branch_include_the_branch_files(
    cx: &mut TestAppContext,
) {
    // `a.php` is in git status and in the branch list: inspected once. `b.php`
    // is committed on the branch only.
    assert_eq!(
        files_inspected_after(cx, true, 2).await.0,
        ["a.php", "b.php"]
    );
}

#[gpui::test]
async fn test_changed_files_without_new_since_branch_use_git_status_only(cx: &mut TestAppContext) {
    assert_eq!(
        files_inspected_after(cx, false, 1).await,
        (vec!["a.php".to_string()], 0)
    );
}

#[gpui::test]
async fn test_toggle_action_reruns_findings_and_flips_the_mode(cx: &mut TestAppContext) {
    let env = branch_env(cx, true, true).await;
    assert_eq!(inspect_a(cx, &env).await.0, vec![1, 3]);
    let buffer = env
        .project
        .update(cx, |project, cx| {
            project.open_local_buffer(env.root.join("a.php"), cx)
        })
        .await
        .unwrap();
    let (_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(env.project.clone(), window, cx)
    });
    cx.executor().allow_parking();
    for (expected_on, expected_rows) in [(true, vec![3]), (false, vec![1, 3])] {
        cx.update(|window, cx| window.dispatch_action(Box::new(ToggleNewSinceBranch), cx));
        for _ in 0..250 {
            cx.run_until_parked();
            if diagnostic_rows(&buffer, cx) == expected_rows {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(diagnostic_rows(&buffer, cx), expected_rows);
        assert_eq!(
            cx.update(|_, cx| new_since_branch::is_on(&env.root, cx)),
            expected_on
        );
    }
}

#[gpui::test]
async fn test_files_to_rerun_include_files_whose_findings_were_all_hidden(cx: &mut TestAppContext) {
    let env = branch_env(cx, false, true).await;
    let file = env.root.join("a.php");
    let rerun = |cx: &mut TestAppContext| {
        cx.update(|cx| new_since_branch::files_to_rerun(&env.project, cx))
    };
    // No diagnostics shown, nothing hidden: nothing to re-run.
    assert_eq!(rerun(cx), Vec::new());
    cx.update(|cx| new_since_branch::mark_hidden(&file, true, cx));
    assert_eq!(rerun(cx), [(env.worktree_id, file.clone())]);
    cx.update(|cx| new_since_branch::mark_hidden(&file, false, cx));
    assert_eq!(rerun(cx), Vec::new());
}

#[gpui::test]
async fn test_clean_filter_marker_is_created_by_plain_git(cx: &mut TestAppContext) {
    // GIT_HARDENING does not stop `filter.<name>.clean`, so plain git in a project
    // folder runs the repo's filter. What stops ours is the trust gate, and on
    // macOS the sandbox.
    let env = branch_env(cx, true, true).await;
    assert!(!env.git_marker.exists());
    #[allow(clippy::disallowed_methods, reason = "blocking git in a test")]
    let output = std::process::Command::new("git")
        .args(["diff", "--merge-base", "main", "--", "a.php"])
        .current_dir(&env.root)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(env.git_marker.exists());
}

#[test]
fn test_changed_files_message_keeps_no_changed_files_wording() {
    let note = || Some("New since branch: nope.".to_string());
    assert_eq!(
        changed_files_message(0, None, None),
        "No changed PHP files."
    );
    assert_eq!(
        changed_files_message(0, None, note()),
        "No changed PHP files. New since branch: nope."
    );
    let problem = "Not a repository.".to_string();
    assert_eq!(
        changed_files_message(0, Some(&problem), note()),
        "Not a repository. New since branch: nope."
    );
    // With files to inspect the runs report the failed base themselves.
    assert_eq!(
        changed_files_message(2, None, note()),
        "Inspecting 2 changed PHP files."
    );
    assert_eq!(
        changed_files_message(1, None, None),
        "Inspecting 1 changed PHP file."
    );
}

#[gpui::test]
async fn test_inspect_path_uses_the_base_it_is_given(cx: &mut TestAppContext) {
    use futures::FutureExt as _;
    // The repo has a real default branch ("main"); a batch hands down its own
    // lookup instead of each file doing another, so the handed-down result wins.
    let env = branch_env(cx, true, true).await;
    switch(&env, true, cx);
    let buffer = env
        .project
        .update(cx, |project, cx| {
            project.open_local_buffer(env.root.join("a.php"), cx)
        })
        .await
        .unwrap();
    cx.executor().allow_parking();
    let given = gpui::Task::ready(Err("Given.".to_string())).shared();
    let report = cx
        .update(|cx| {
            inspect_path_with(
                &env.project,
                env.worktree_id,
                env.root.join("a.php"),
                Some(given),
                cx,
            )
        })
        .await;
    cx.run_until_parked();
    assert_eq!(
        report.notes,
        ["New since branch: Given. Showing all findings."]
    );
    assert_eq!(diagnostic_rows(&buffer, cx), vec![1, 3]);
    assert!(!git_ran(&env));
}

#[gpui::test]
async fn test_a_batch_looks_up_the_base_once_per_folder(cx: &mut TestAppContext) {
    // Two files (`a.php`, `b.php`) in one folder: one lookup, shared by the file
    // list and both runs.
    let (files, lookups) = files_inspected_after(cx, true, 2).await;
    assert_eq!(files, ["a.php", "b.php"]);
    assert_eq!(lookups, 1);
}

#[gpui::test]
async fn test_a_single_save_looks_up_the_base_beside_the_tools(cx: &mut TestAppContext) {
    use futures::FutureExt as _;
    let env = branch_env(cx, true, true).await;
    switch(&env, true, cx);
    let buffer = env
        .project
        .update(cx, |project, cx| {
            project.open_local_buffer(env.root.join("a.php"), cx)
        })
        .await
        .unwrap();
    cx.executor().allow_parking();
    // A lookup that only finishes once PHPCS has been started: it is awaited after
    // the tools, not before them (before them it would time out, ~3 s).
    let log = env.phpcs_log.clone();
    let base = cx
        .background_spawn(async move {
            // The test scheduler runs background tasks on one thread: yield, never
            // sleep, so the tools can start.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while std::time::Instant::now() < deadline {
                if log.exists() {
                    return Ok("main".to_string());
                }
                let mut yielded = false;
                std::future::poll_fn(|task| {
                    if yielded {
                        return std::task::Poll::Ready(());
                    }
                    yielded = true;
                    task.waker().wake_by_ref();
                    std::task::Poll::Pending
                })
                .await;
            }
            Err("The tools never started.".to_string())
        })
        .shared();
    let report = cx
        .update(|cx| {
            inspect_path_with(
                &env.project,
                env.worktree_id,
                env.root.join("a.php"),
                Some(base),
                cx,
            )
        })
        .await;
    cx.run_until_parked();
    assert_eq!(report.notes, Vec::<String>::new());
    assert_eq!(diagnostic_rows(&buffer, cx), vec![3]);
}

/// A trusted folder and an unrelated one, each with a `vendor/bin/phpcs` that
/// leaves a `ran` file in that folder's scratch folder when it runs.
struct ToolTrustEnv {
    project: Entity<Project>,
    trusted_id: WorktreeId,
    trusted_file: PathBuf,
    other_file: PathBuf,
}

impl ToolTrustEnv {
    fn ran(file: &Path) -> bool {
        file.parent()
            .is_some_and(|folder| tool_process::scratch_dir(folder).join("ran").exists())
    }

    /// Upstream trust for a worktree, which is what `can_trust` says.
    fn upstream_trusts(&self, id: WorktreeId, cx: &mut TestAppContext) -> bool {
        cx.update(|cx| {
            let store = project::trusted_worktrees::TrustedWorktrees::try_get_global(cx)
                .expect("trust store");
            let worktree_store = self.project.read(cx).worktree_store();
            store.update(cx, |store, cx| store.can_trust(&worktree_store, id, cx))
        })
    }

    /// Opens `other/x.php` on its own, as Zed does for a file outside the project.
    /// The worktree is returned too: the project holds invisible ones weakly.
    async fn open_other(
        &self,
        visible: bool,
        cx: &mut TestAppContext,
    ) -> (WorktreeId, Entity<project::Worktree>) {
        self.open(&self.other_file, visible, cx).await
    }

    async fn open(
        &self,
        path: &Path,
        visible: bool,
        cx: &mut TestAppContext,
    ) -> (WorktreeId, Entity<project::Worktree>) {
        let (worktree, _) = self
            .project
            .update(cx, |project, cx| {
                project.find_or_create_worktree(path, visible, cx)
            })
            .await
            .unwrap();
        cx.run_until_parked();
        (
            worktree.read_with(cx, |worktree, _| worktree.id()),
            worktree,
        )
    }

    async fn inspect(&self, id: WorktreeId, file: &Path, cx: &mut TestAppContext) -> Report {
        cx.executor().allow_parking();
        let report = cx
            .update(|cx| inspect_path(&self.project, id, file.to_path_buf(), cx))
            .await;
        cx.run_until_parked();
        report
    }
}

async fn tool_trust_env(cx: &mut TestAppContext) -> ToolTrustEnv {
    let base = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    let stub_php = base.join("php-stub");
    fs::write(&stub_php, "#!/bin/sh\necho 'PHP 8.3.0 (cli)'\n").unwrap();
    fs::set_permissions(&stub_php, fs::Permissions::from_mode(0o755)).unwrap();
    let mut files = Vec::new();
    for folder in ["trusted", "other"] {
        let dir = base.join(folder);
        fs::create_dir_all(dir.join("vendor/bin")).unwrap();
        let phpcs = dir.join("vendor/bin/phpcs");
        fs::write(
            &phpcs,
            format!(
                "#!/bin/sh\n: > '{}'\necho '{{\"totals\":{{\"errors\":0,\"warnings\":0,\"fixable\":0}},\"files\":{{}}}}'\n",
                made_scratch_dir(&dir).join("ran").display()
            ),
        )
        .unwrap();
        fs::set_permissions(&phpcs, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(dir.join("x.php"), "<?php\n").unwrap();
        files.push(dir.join("x.php"));
    }
    let (trusted_file, other_file) = (files.remove(0), files.remove(0));

    use gpui::BorrowAppContext as _;
    let app_state = cx.update(|cx| {
        cx.set_global(db::AppDatabase::test_new());
        let app_state = workspace::AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
        init(cx);
        project::trusted_worktrees::init(Default::default(), cx);
        cx.update_global::<settings::SettingsStore, _>(|store, cx| {
            store
                .set_user_settings(
                    &serde_json::json!({ "zenith": { "inspections": { "run_on_save": false, "phpstan": false } } })
                        .to_string(),
                    cx,
                )
                .unwrap();
        });
        cx.set_global(ToolEnvironment {
            php_candidates: vec![stub_php.clone()],
            path_dirs: Vec::new(),
        });
        app_state
    });
    let fake = app_state.fs.as_fake();
    for folder in ["trusted", "other"] {
        fake.insert_tree(
            base.join(folder).to_str().unwrap(),
            serde_json::json!({ "x.php": "<?php\n" }),
        )
        .await;
    }
    let project = Project::test_with_worktree_trust(
        app_state.fs.clone(),
        [base.join("trusted").as_path()],
        cx,
    )
    .await;
    cx.run_until_parked();
    let trusted_id = project.read_with(cx, |project, cx| {
        project.worktrees(cx).next().unwrap().read(cx).id()
    });
    cx.update(|cx| {
        let store =
            project::trusted_worktrees::TrustedWorktrees::try_get_global(cx).expect("trust store");
        let worktree_store = project.read(cx).worktree_store();
        store.update(cx, |store, cx| {
            store.trust(
                &worktree_store,
                [project::trusted_worktrees::PathTrust::Worktree(trusted_id)]
                    .into_iter()
                    .collect(),
                cx,
            )
        });
    });
    ToolTrustEnv {
        project,
        trusted_id,
        trusted_file,
        other_file,
    }
}

#[gpui::test]
async fn test_a_file_in_a_trusted_folder_gets_its_project_tool(cx: &mut TestAppContext) {
    // Positive control: the tool runs here, so "not run" below means refused.
    let env = tool_trust_env(cx).await;
    env.inspect(env.trusted_id, &env.trusted_file, cx).await;
    assert!(ToolTrustEnv::ran(&env.trusted_file));
}

#[gpui::test]
async fn test_a_single_file_outside_a_trusted_folder_never_runs_its_folders_tools(
    cx: &mut TestAppContext,
) {
    let env = tool_trust_env(cx).await;
    let (id, _worktree) = env.open_other(true, cx).await;
    // The premise: upstream trusts the file because the other folder is trusted.
    assert!(env.upstream_trusts(id, cx));
    let report = env.inspect(id, &env.other_file, cx).await;
    assert!(!ToolTrustEnv::ran(&env.other_file));
    // Said, so the file is not silently skipped.
    assert_eq!(
        report.notes,
        ["x.php is outside your trusted folders. Open its folder to run its PHP tools."]
    );
    assert_eq!(report.errors, Vec::<String>::new());
    // Git is held back the same way.
    let base = cx
        .update(|cx| new_since_branch::base_branch(&env.project, id, cx))
        .await;
    assert_eq!(base, Err("The project is not trusted.".to_string()));
}

#[gpui::test]
async fn test_an_invisible_worktree_never_runs_its_folders_tools(cx: &mut TestAppContext) {
    let env = tool_trust_env(cx).await;
    let (id, _worktree) = env.open_other(false, cx).await;
    assert!(env.upstream_trusts(id, cx));
    env.inspect(id, &env.other_file, cx).await;
    assert!(!ToolTrustEnv::ran(&env.other_file));
}

#[gpui::test]
async fn test_an_invisible_folder_worktree_never_runs_its_own_tools(cx: &mut TestAppContext) {
    // A directory (not a file) opened invisibly: its root is the folder itself.
    let env = tool_trust_env(cx).await;
    let folder = env.other_file.parent().unwrap().to_path_buf();
    let (id, worktree) = env.open(&folder, false, cx).await;
    worktree.read_with(cx, |worktree, _| {
        assert!(!worktree.is_single_file() && !worktree.is_visible());
    });
    assert!(env.upstream_trusts(id, cx));
    let report = env.inspect(id, &env.other_file, cx).await;
    assert!(!ToolTrustEnv::ran(&env.other_file));
    assert_eq!(report.notes.len(), 1);
}

#[test]
fn test_trust_messages_tell_the_cases_apart() {
    use zenith_php_tools::Trust;
    assert_eq!(trust_message(Trust::Trusted), None);
    assert_eq!(
        trust_message(Trust::Untrusted),
        Some("Trust this project to run its PHP tools.")
    );
    assert_eq!(
        trust_message(Trust::OutsideTrustedFolders),
        Some("This file is outside your trusted folders. Open its folder to run its PHP tools.")
    );
}

#[gpui::test]
async fn test_a_single_file_inside_a_trusted_folder_gets_its_folders_tool(cx: &mut TestAppContext) {
    let env = tool_trust_env(cx).await;
    // The file's own worktree (`create_worktree` does not reuse the folder's).
    let worktree = env
        .project
        .update(cx, |project, cx| {
            project.worktree_store().update(cx, |store, cx| {
                store.create_worktree(&env.trusted_file, true, cx)
            })
        })
        .await
        .unwrap();
    cx.run_until_parked();
    let id = worktree.read_with(cx, |worktree, _| {
        assert!(worktree.is_single_file());
        worktree.id()
    });
    assert_ne!(id, env.trusted_id);
    env.inspect(id, &env.trusted_file, cx).await;
    assert!(ToolTrustEnv::ran(&env.trusted_file));
}

#[test]
fn test_inspection_failure_parts() {
    assert_eq!(
        failure_parts(&["a".to_string(), "b".to_string()]),
        ("PHP inspections failed", "a\nb".to_string())
    );
}

#[test]
fn test_token_end_covers_the_token_at_the_column() {
    // A word runs through letters, digits, `_` and `$`; the end is exclusive.
    assert_eq!(token_end("echo $foo;", 6), Some(10));
    assert_eq!(token_end("foo_bar1(", 1), Some(9));
    // The last character of the line still has a token.
    assert_eq!(token_end("echo $foo;", 10), Some(11));
    // A run of blanks is one token, tabs included.
    assert_eq!(token_end("    $a = 1;", 1), Some(5));
    assert_eq!(token_end("\t\tfoo", 1), Some(3));
    // Anything else is a single character.
    assert_eq!(token_end("a-b", 2), Some(3));
    // UTF-16 columns: `$s = '` is six units, the emoji takes columns 7 and 8.
    assert_eq!(token_end("$s = '😀a';", 7), Some(9));
    // Mid-word starts at the column, not the word's start.
    assert_eq!(token_end("foo_bar1(", 5), Some(9));
}

#[test]
fn test_token_end_is_none_outside_the_line() {
    assert_eq!(token_end("abc", 4), None);
    assert_eq!(token_end("", 1), None);
    assert_eq!(token_end("abc", 0), None);
}

#[test]
fn test_token_end_scans_a_one_mib_line_in_linear_time() {
    let line = "a".repeat(1024 * 1024);
    let started = std::time::Instant::now();
    assert_eq!(token_end(&line, 1), Some(1_048_577));
    assert_eq!(token_end(&line, 1_048_576), Some(1_048_577));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn test_fix_tab_columns_sets_the_end_after_mapping_tabs() {
    let mut problems = vec![Problem {
        path: PathBuf::from("/p/a.php"),
        line: 2,
        column: 9,
        end_column: None,
        severity: Severity::Error,
        message: String::new(),
        rule: None,
    }];
    fix_tab_columns(&mut problems, "<?php\n\t\t$foo = 1;\n", 4);
    assert_eq!(problems[0].column, 3);
    assert_eq!(problems[0].end_column, Some(7));
    // A line the file does not have keeps what PHPCS said.
    let mut missing = vec![Problem {
        line: 9,
        ..problems[0].clone()
    }];
    missing[0].end_column = None;
    fix_tab_columns(&mut missing, "<?php\n", 4);
    assert_eq!(missing[0].end_column, None);
}

#[test]
fn test_publish_range_spans_the_token_for_phpcs_only() {
    let problem = |end_column| Problem {
        path: PathBuf::from("/project/a.php"),
        line: 1,
        column: 6,
        end_column,
        severity: Severity::Error,
        message: "m".into(),
        rule: None,
    };
    let range = |analyzer, end_column| {
        let params = publish_params(
            analyzer,
            Path::new("/project/a.php"),
            &[problem(end_column)],
        )
        .expect("params");
        params.diagnostics[0].range
    };
    assert_eq!(
        range(Analyzer::Phpcs, Some(10)),
        lsp::Range::new(lsp::Position::new(0, 5), lsp::Position::new(0, 9))
    );
    // No end (PHPStan, or a file too big to read): the zero-width range as before.
    let zero = lsp::Range::new(lsp::Position::new(0, 5), lsp::Position::new(0, 5));
    assert_eq!(range(Analyzer::Phpstan, None), zero);
    assert_eq!(range(Analyzer::Phpcs, None), zero);
    // An end at or before the start never inverts the range.
    assert_eq!(range(Analyzer::Phpcs, Some(6)), zero);
    assert_eq!(range(Analyzer::Phpcs, Some(2)), zero);
}

// "PHPCBF: fix the whole file" on Alt+Enter. A real `vendor/bin/phpcbf` stub
// (leaves `phpcbf-ran`, rewrites the file to `fixed`) runs only if the one
// `FixFileWithPhpcbf` handler lets it.
thread_local! {
    /// What `notify` said, since the toast text can't be read back in a test.
    pub(crate) static NOTICES: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

const BROKEN_PHP: &str = "<?php\nfunction foo() {}  \n";

struct PhpcbfEnv {
    root: PathBuf,
    workspace: Entity<Workspace>,
    file: PathBuf,
    ran: PathBuf,
    project: Entity<Project>,
    editor: Entity<editor::Editor>,
    buffer: Entity<Buffer>,
}

/// `a.php` open in a workspace, `trusted` or not, with the stub phpcbf.
async fn phpcbf_env(
    cx: &mut TestAppContext,
    trusted: bool,
) -> (PhpcbfEnv, &mut gpui::VisualTestContext) {
    NOTICES.with(|notices| notices.borrow_mut().clear());
    let root = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(root.keep()).unwrap();
    let root_path = root.to_str().unwrap().to_string();
    let bin = root.join("vendor/bin");
    fs::create_dir_all(&bin).unwrap();
    let ran = made_scratch_dir(&root).join("phpcbf-ran");
    fs::write(
        bin.join("phpcbf"),
        format!(
            "#!/bin/sh\n: > '{}'\nfor last; do :; done\nprintf 'fixed\\n' > \"$last\"\nexit 1\n",
            ran.display()
        ),
    )
    .unwrap();
    fs::set_permissions(bin.join("phpcbf"), fs::Permissions::from_mode(0o755)).unwrap();
    let stub_php = root.join("php-stub");
    fs::write(&stub_php, "#!/bin/sh\necho 'PHP 8.3.0 (cli)'\n").unwrap();
    fs::set_permissions(&stub_php, fs::Permissions::from_mode(0o755)).unwrap();
    let file = root.join("a.php");
    fs::write(&file, BROKEN_PHP).unwrap();

    use gpui::BorrowAppContext as _;
    let app_state = cx.update(|cx| {
        cx.set_global(db::AppDatabase::test_new());
        let app_state = workspace::AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
        if !trusted {
            project::trusted_worktrees::init(Default::default(), cx);
        }
        cx.update_global::<settings::SettingsStore, _>(|store, cx| {
            store
                .set_user_settings(
                    &serde_json::json!({ "zenith": { "inspections": { "run_on_save": false, "phpstan": false } } })
                        .to_string(),
                    cx,
                )
                .unwrap();
        });
        init(cx);
        cx.set_global(ToolEnvironment {
            php_candidates: vec![stub_php.clone()],
            path_dirs: Vec::new(),
        });
        app_state
    });
    app_state
        .fs
        .as_fake()
        .insert_tree(
            &root_path,
            serde_json::json!({ "a.php": BROKEN_PHP, "b.php": "<?php\n" }),
        )
        .await;
    let project = if trusted {
        Project::test(app_state.fs.clone(), [Path::new(&root_path)], cx).await
    } else {
        Project::test_with_worktree_trust(app_state.fs.clone(), [Path::new(&root_path)], cx).await
    };
    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
    let item = workspace
        .update_in(cx, |workspace, window, cx| {
            workspace.open_abs_path(file.clone(), workspace::OpenOptions::default(), window, cx)
        })
        .await
        .unwrap();
    let editor = item.downcast::<editor::Editor>().unwrap();
    cx.run_until_parked();
    let buffer = editor.read_with(cx, |editor, cx| {
        editor.buffer().read(cx).as_singleton().unwrap()
    });
    (
        PhpcbfEnv {
            root,
            workspace,
            file,
            ran,
            project,
            editor,
            buffer,
        },
        cx,
    )
}

impl PhpcbfEnv {
    /// Findings of `analyzer` on `lines` (1-based).
    fn publish(&self, analyzer: Analyzer, lines: &[u32], cx: &mut gpui::VisualTestContext) {
        let problems: Vec<Problem> = lines
            .iter()
            .enumerate()
            .map(|(ix, line)| Problem {
                path: self.file.clone(),
                line: *line,
                column: 6,
                severity: Severity::Error,
                end_column: None,
                message: "m".into(),
                rule: Some(format!("Rule.N{ix}")),
            })
            .collect();
        self.project.update(cx, |project, cx| {
            project.lsp_store().update(cx, |lsp_store, cx| {
                push_diagnostics(lsp_store, analyzer, &self.file, &problems, cx).unwrap();
            })
        });
        cx.run_until_parked();
    }

    fn set_phpcs_setting(&self, on: bool, cx: &mut gpui::VisualTestContext) {
        use gpui::BorrowAppContext as _;
        cx.update(|_, cx| {
            cx.update_global::<settings::SettingsStore, _>(|store, cx| {
                store
                    .set_user_settings(
                        &serde_json::json!({ "zenith": { "inspections": { "run_on_save": false, "phpstan": false, "phpcs": on } } })
                            .to_string(),
                        cx,
                    )
                    .unwrap();
            });
        });
    }

    fn notices(&self) -> Vec<String> {
        NOTICES.with(|notices| notices.borrow().clone())
    }

    /// Waits for the real phpcbf process (or ~0.3 s for one that must not run).
    fn settle(&self, expect_run: bool, cx: &mut gpui::VisualTestContext) {
        cx.executor().allow_parking();
        let rounds = if expect_run { 250 } else { 15 };
        for _ in 0..rounds {
            cx.run_until_parked();
            if expect_run && self.ran.exists() && !self.notices().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        cx.run_until_parked();
    }
}

/// The Alt+Enter menu of `editor` with the cursor on `row`, as titles; closes it.
fn code_action_titles(
    editor: &Entity<editor::Editor>,
    row: u32,
    cx: &mut gpui::VisualTestContext,
) -> Vec<String> {
    open_code_actions(editor, row, cx);
    let titles = menu_titles(editor, cx);
    cx.dispatch_action(editor::actions::Cancel);
    cx.run_until_parked();
    titles
}

fn place_cursor(editor: &Entity<editor::Editor>, row: u32, cx: &mut gpui::VisualTestContext) {
    use gpui::Focusable as _;
    editor.update_in(cx, |editor, window, cx| {
        window.focus(&editor.focus_handle(cx), cx);
        editor.change_selections(Default::default(), window, cx, |s| {
            s.select_ranges([text::Point::new(row, 2)..text::Point::new(row, 2)])
        });
    });
    // The editor fetches the actions for a selection after a debounce.
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
}

fn open_code_actions(editor: &Entity<editor::Editor>, row: u32, cx: &mut gpui::VisualTestContext) {
    place_cursor(editor, row, cx);
    cx.dispatch_action(editor::actions::ToggleCodeActions::default());
    cx.run_until_parked();
}

/// For an editor that is not in the window's tree, where no action can be
/// dispatched to it: the same method the action calls.
fn titles_without_dispatch(
    editor: &Entity<editor::Editor>,
    row: u32,
    cx: &mut gpui::VisualTestContext,
) -> Vec<String> {
    place_cursor(editor, row, cx);
    editor.update_in(cx, |editor, window, cx| {
        editor.toggle_code_actions(&editor::actions::ToggleCodeActions::default(), window, cx)
    });
    cx.run_until_parked();
    menu_titles(editor, cx)
}

fn menu_titles(editor: &Entity<editor::Editor>, cx: &mut gpui::VisualTestContext) -> Vec<String> {
    editor.read_with(cx, |editor, _| {
        match editor.context_menu().borrow().as_ref() {
            Some(editor::code_context_menus::CodeContextMenu::CodeActions(menu)) => (0..)
                .map_while(|ix| menu.actions.get(ix))
                .map(|item| item.label())
                .collect(),
            _ => Vec::new(),
        }
    })
}

/// Picks the PHPCBF entry of the open menu with Enter's own action.
fn confirm_phpcbf(editor: &Entity<editor::Editor>, cx: &mut gpui::VisualTestContext) {
    let ix = menu_titles(editor, cx)
        .iter()
        .position(|title| title == phpcbf_action::TITLE)
        .expect("the PHPCBF action is in the menu");
    cx.dispatch_action(editor::actions::ConfirmCodeAction { item_ix: Some(ix) });
}

fn count(titles: &[String]) -> usize {
    titles
        .iter()
        .filter(|title| title.as_str() == phpcbf_action::TITLE)
        .count()
}

#[gpui::test]
async fn test_three_phpcs_findings_on_a_line_offer_the_fix_exactly_once(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2, 2, 2], cx);
    let titles = code_action_titles(&env.editor, 1, cx);
    assert_eq!(count(&titles), 1, "{titles:?}");
    // The suppress actions are still there beside it.
    assert!(
        titles.iter().any(|title| title.starts_with("Suppress ")),
        "{titles:?}"
    );
    let actions = cx.update(|window, cx| {
        let snapshot = env.buffer.read(cx).snapshot();
        let at = snapshot.anchor_before(text::Point::new(1, 2));
        PhpcbfProvider::actions(&env.buffer, at..at, window, cx)
    });
    assert_eq!(actions.len(), 1);
    let project::LspAction::Action(lsp_action) = &actions[0].lsp_action else {
        panic!("not an lsp action");
    };
    assert_eq!(lsp_action.kind, Some(lsp::CodeActionKind::QUICKFIX));
    // A line without a finding gets none.
    assert_eq!(count(&code_action_titles(&env.editor, 0, cx)), 0);
}

#[gpui::test]
async fn test_a_phpstan_finding_alone_offers_no_phpcbf(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpstan, &[2], cx);
    let titles = code_action_titles(&env.editor, 1, cx);
    // Control: the menu works and shows PHPStan's own action.
    assert!(
        titles.iter().any(|title| title.contains("PHPStan")),
        "{titles:?}"
    );
    assert_eq!(count(&titles), 0, "{titles:?}");
}

#[gpui::test]
async fn test_no_findings_offer_no_phpcbf(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    assert_eq!(count(&code_action_titles(&env.editor, 1, cx)), 0);
}

#[gpui::test]
async fn test_a_multibuffer_editor_is_not_offered_the_fix(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    let multi = cx.update(|_, cx| {
        let buffer = env.buffer.clone();
        cx.new(|cx| {
            let mut multi = editor::MultiBuffer::new(language::Capability::ReadWrite);
            multi.set_excerpts_for_path(
                editor::PathKey::sorted(0),
                buffer,
                [text::Point::new(0, 0)..text::Point::new(2, 0)],
                0,
                cx,
            );
            multi
        })
    });
    use gpui::VisualContext as _;
    assert!(!multi.read_with(cx, |multi, _| multi.is_singleton()));
    let project = env.project.clone();
    let results = cx.new_window_entity(|window, cx| {
        editor::Editor::new(editor::EditorMode::full(), multi, Some(project), window, cx)
    });
    let titles = titles_without_dispatch(&results, 1, cx);
    // Control: the menu works here, and the singleton editor of the same buffer
    // is offered the fix.
    assert!(
        titles.iter().any(|title| title.starts_with("Suppress ")),
        "{titles:?}"
    );
    assert_eq!(count(&titles), 0, "{titles:?}");
    assert_eq!(count(&code_action_titles(&env.editor, 1, cx)), 1);
}

#[gpui::test]
async fn test_phpcs_switched_off_offers_no_phpcbf(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    assert_eq!(count(&code_action_titles(&env.editor, 1, cx)), 1);
    // Switched off but the old findings not cleared yet: no offer.
    env.set_phpcs_setting(false, cx);
    assert_eq!(count(&code_action_titles(&env.editor, 1, cx)), 0);
    // Then the run that clears them.
    env.publish(Analyzer::Phpcs, &[], cx);
    assert_eq!(count(&code_action_titles(&env.editor, 1, cx)), 0);
    // Back on, with findings again: offered again.
    env.set_phpcs_setting(true, cx);
    env.publish(Analyzer::Phpcs, &[2], cx);
    assert_eq!(count(&code_action_titles(&env.editor, 1, cx)), 1);
}

#[gpui::test]
async fn test_applying_the_fix_rewrites_the_saved_file(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    open_code_actions(&env.editor, 1, cx);
    confirm_phpcbf(&env.editor, cx);
    env.settle(true, cx);
    assert!(env.ran.exists());
    assert_eq!(project_text(&env, "a.php", cx).await, "fixed\n");
    assert_eq!(env.notices(), ["PHPCBF fixed the file."]);
}

#[gpui::test]
async fn test_applying_the_fix_on_a_dirty_buffer_asks_to_save_first(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    env.buffer.update(cx, |buffer, cx| {
        let end = buffer.len();
        buffer.edit([(end..end, "// x\n")], None, cx)
    });
    assert!(env.buffer.read_with(cx, |buffer, _| buffer.is_dirty()));
    open_code_actions(&env.editor, 1, cx);
    confirm_phpcbf(&env.editor, cx);
    env.settle(false, cx);
    assert_eq!(
        env.notices(),
        ["Save the file first; PHPCBF fixes the saved file."]
    );
    assert!(!env.ran.exists());
    assert_eq!(fs::read_to_string(&env.file).unwrap(), BROKEN_PHP);
}

#[gpui::test]
async fn test_applying_the_fix_in_an_untrusted_folder_never_runs_phpcbf(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, false).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    // The offer itself is harmless; the handler is what refuses.
    open_code_actions(&env.editor, 1, cx);
    confirm_phpcbf(&env.editor, cx);
    env.settle(false, cx);
    assert_eq!(env.notices(), ["Trust this project to run its PHP tools."]);
    assert!(!env.ran.exists());
    assert_eq!(fs::read_to_string(&env.file).unwrap(), BROKEN_PHP);
}

// The fix runs on the workspace's active item, so an editor offers it only
// while that item is the file the editor shows.
impl PhpcbfEnv {
    /// How many actions the provider gives for row 1 of `a.php`'s buffer.
    fn offered(&self, cx: &mut gpui::VisualTestContext) -> usize {
        cx.update(|window, cx| {
            let snapshot = self.buffer.read(cx).snapshot();
            let at = snapshot.anchor_before(text::Point::new(1, 2));
            PhpcbfProvider::actions(&self.buffer, at..at, window, cx).len()
        })
    }

    async fn activate(&self, name: &str, cx: &mut gpui::VisualTestContext) {
        let path = self.root.join(name);
        self.workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(path, workspace::OpenOptions::default(), window, cx)
            })
            .await
            .unwrap();
        cx.run_until_parked();
    }

    fn active_path(&self, cx: &mut gpui::VisualTestContext) -> Option<String> {
        self.workspace.read_with(cx, |workspace, cx| {
            let item = workspace.active_item(cx)?;
            Some(item.project_path(cx)?.path.as_unix_str().to_string())
        })
    }
}

#[gpui::test]
async fn test_the_fix_is_not_offered_while_another_file_is_the_active_item(
    cx: &mut TestAppContext,
) {
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    assert_eq!(env.active_path(cx).as_deref(), Some("a.php"));
    assert_eq!(env.offered(cx), 1);
    env.activate("b.php", cx).await;
    assert_eq!(env.active_path(cx).as_deref(), Some("b.php"));
    assert_eq!(env.offered(cx), 0);
    env.activate("a.php", cx).await;
    assert_eq!(env.offered(cx), 1);
}

#[gpui::test]
async fn test_the_fix_is_not_offered_without_an_active_item(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    assert_eq!(env.offered(cx), 1);
    let id = env.editor.entity_id();
    env.workspace.update_in(cx, |workspace, window, cx| {
        let pane = workspace.active_pane().clone();
        pane.update(cx, |pane, cx| {
            pane.remove_item(id, false, false, window, cx)
        });
    });
    cx.run_until_parked();
    assert_eq!(env.active_path(cx), None);
    assert_eq!(env.offered(cx), 0);
}

#[gpui::test]
async fn test_the_fix_is_not_offered_in_a_window_that_is_not_a_workspace(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    // Control: the same buffer and findings, in the workspace window.
    assert_eq!(env.offered(cx), 1);
    let (buffer, project) = (env.buffer.clone(), env.project.clone());
    let (opening_buffer, opening_project) = (buffer.clone(), project.clone());
    let opening = cx.update(|_, cx| {
        cx.open_window(gpui::WindowOptions::default(), move |window, cx| {
            let multi = editor::MultiBuffer::build_from_buffer(opening_buffer, cx);
            cx.new(|cx| {
                editor::Editor::new(
                    editor::EditorMode::full(),
                    multi,
                    Some(opening_project),
                    window,
                    cx,
                )
            })
        })
    });
    let handle = opening.await.unwrap();
    let offered = cx.update(|_, cx| {
        handle
            .update(cx, |_, window, cx| {
                let snapshot = buffer.read(cx).snapshot();
                let at = snapshot.anchor_before(text::Point::new(1, 2));
                PhpcbfProvider::actions(&buffer, at..at, window, cx).len()
            })
            .unwrap()
    });
    assert_eq!(offered, 0);
}

#[gpui::test]
async fn test_the_same_file_in_a_second_pane_is_still_offered(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    let file = env.file.clone();
    env.workspace
        .update_in(cx, |workspace, window, cx| {
            workspace.split_abs_path(file, true, window, cx)
        })
        .await
        .unwrap();
    cx.run_until_parked();
    assert_eq!(env.workspace.read_with(cx, |ws, _| ws.panes().len()), 2);
    assert_eq!(env.active_path(cx).as_deref(), Some("a.php"));
    assert_eq!(env.offered(cx), 1);
}

#[gpui::test]
async fn test_applying_the_fix_after_another_file_became_active_runs_nothing(
    cx: &mut TestAppContext,
) {
    use editor::CodeActionProvider as _;
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    let action = cx.update(|window, cx| {
        let snapshot = env.buffer.read(cx).snapshot();
        let at = snapshot.anchor_before(text::Point::new(1, 2));
        PhpcbfProvider::actions(&env.buffer, at..at, window, cx).remove(0)
    });
    // The menu is open on a.php; then b.php becomes the active item.
    env.activate("b.php", cx).await;
    let applied = cx.update(|window, cx| {
        PhpcbfProvider.apply_code_action(env.buffer.clone(), action.clone(), true, window, cx)
    });
    assert!(applied.await.is_err());
    env.settle(false, cx);
    assert!(!env.ran.exists());
    assert_eq!(env.notices(), Vec::<String>::new());
    assert_eq!(project_text(&env, "a.php", cx).await, BROKEN_PHP);
    // Control: with a.php active again the same action runs the fix.
    env.activate("a.php", cx).await;
    let applied = cx.update(|window, cx| {
        PhpcbfProvider.apply_code_action(env.buffer.clone(), action, true, window, cx)
    });
    assert!(applied.await.is_ok());
    env.settle(true, cx);
    assert!(env.ran.exists());
    assert_eq!(project_text(&env, "a.php", cx).await, "fixed\n");
}

#[gpui::test]
async fn test_the_fix_is_not_offered_in_a_project_that_is_not_local(cx: &mut TestAppContext) {
    use editor::CodeActionProvider as _;
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    // Control: a local project offers it, and the same action applies.
    assert!(env.project.read_with(cx, |project, _| project.is_local()));
    assert_eq!(env.offered(cx), 1);
    let action = cx.update(|window, cx| {
        let snapshot = env.buffer.read(cx).snapshot();
        let at = snapshot.anchor_before(text::Point::new(1, 2));
        PhpcbfProvider::actions(&env.buffer, at..at, window, cx).remove(0)
    });
    // The same project seen through collab: not local.
    env.project
        .update(cx, |project, _| project.mark_as_collab_for_testing());
    assert!(env.project.read_with(cx, |project, _| !project.is_local()));
    assert_eq!(env.offered(cx), 0);
    assert_eq!(count(&code_action_titles(&env.editor, 1, cx)), 0);
    // An action from a menu opened earlier is refused too: nothing runs.
    let applied = cx.update(|window, cx| {
        PhpcbfProvider.apply_code_action(env.buffer.clone(), action, true, window, cx)
    });
    assert!(applied.await.is_err());
    env.settle(false, cx);
    assert!(!env.ran.exists());
    assert_eq!(env.notices(), Vec::<String>::new());
    assert_eq!(fs::read_to_string(&env.file).unwrap(), BROKEN_PHP);
}

#[gpui::test]
async fn test_applying_an_action_that_is_not_the_phpcbf_one_runs_nothing(cx: &mut TestAppContext) {
    use editor::CodeActionProvider as _;
    let (env, cx) = phpcbf_env(cx, true).await;
    env.publish(Analyzer::Phpcs, &[2], cx);
    let at = cx.update(|_, cx| {
        env.buffer
            .read(cx)
            .snapshot()
            .anchor_before(text::Point::new(1, 2))
    });
    let action = |server_id, data: Option<serde_json::Value>| project::CodeAction {
        server_id,
        range: at..at,
        lsp_action: project::LspAction::Action(Box::new(lsp::CodeAction {
            title: phpcbf_action::TITLE.to_string(),
            kind: Some(lsp::CodeActionKind::QUICKFIX),
            data,
            ..lsp::CodeAction::default()
        })),
        resolved: true,
    };
    let foreign = [
        // Right marker, another analyzer's server.
        action(
            Analyzer::Phpstan.server_id(),
            Some(serde_json::json!({ "phpcbf": true })),
        ),
        // PHPCS's server, but no marker.
        action(Analyzer::Phpcs.server_id(), None),
        // PHPCS's server, marker not `true`.
        action(
            Analyzer::Phpcs.server_id(),
            Some(serde_json::json!({ "phpcbf": "true" })),
        ),
        action(
            Analyzer::Phpcs.server_id(),
            Some(serde_json::json!({ "phpcbf": false })),
        ),
    ];
    for action in foreign {
        let applied = cx.update(|window, cx| {
            PhpcbfProvider.apply_code_action(env.buffer.clone(), action, true, window, cx)
        });
        assert!(applied.await.is_err());
    }
    env.settle(false, cx);
    assert!(!env.ran.exists());
    assert_eq!(env.notices(), Vec::<String>::new());
    assert_eq!(fs::read_to_string(&env.file).unwrap(), BROKEN_PHP);
}

// The tools are project code: they read the project and write nothing but their
// own scratch folder (and, for PHPCBF, the one file being fixed).

/// A stub `tool` in `root` that runs `body`, then exits with `code`.
fn write_stub_tool(root: &Path, tool: &str, body: &str, code: i32) {
    let path = root.join("vendor/bin").join(tool);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, format!("#!/bin/sh\n{body}\nexit {code}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// The tools' scratch folder, made up front: a tool started without the sandbox must
/// leave its marker there as well, or "did not run" would prove nothing.
fn made_scratch_dir(root: &Path) -> PathBuf {
    let scratch = tool_process::scratch_dir(root);
    fs::create_dir_all(&scratch).unwrap();
    scratch
}

const EMPTY_REPORT: &str =
    r#"echo '{"totals":{"errors":0,"warnings":0,"fixable":0},"files":{},"errors":[]}'"#;

#[cfg(target_os = "macos")]
#[gpui::test]
#[allow(clippy::disallowed_methods)]
async fn test_project_tools_write_nothing_in_the_project_or_outside_it(cx: &mut TestAppContext) {
    let root = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    let outside = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    fs::write(root.join("phpstan.neon"), "parameters:\n").unwrap();
    let file = root.join("a.php");
    fs::write(&file, "<?php\n").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    // Positive control: outside the sandbox `nc` gets through.
    let port_text = port.to_string();
    let nc = std::process::Command::new("/usr/bin/nc")
        .args(["-z", "-w", "2", "127.0.0.1", &port_text])
        .status()
        .unwrap();
    assert!(nc.success() && listener.accept().is_ok());
    cx.executor().allow_parking();
    for tool in ["phpcs", "phpstan", "phpcbf"] {
        write_stub_tool(
            &root,
            tool,
            &format!(
                "echo x > '{0}/{tool}-in'\necho x > '{1}/{tool}-out'\n/usr/bin/nc -z -w 2 127.0.0.1 {port}\necho x > \"$TMPDIR/{tool}-ran\"\n{EMPTY_REPORT}",
                root.display(),
                outside.display()
            ),
            0,
        );
        let (r, f) = (root.clone(), file.clone());
        cx.background_spawn(async move {
            let php = Path::new("/no/php");
            match tool {
                "phpcs" => drop(run(Analyzer::Phpcs, &r, &f, php, None, &[]).await),
                "phpstan" => drop(run(Analyzer::Phpstan, &r, &f, php, None, &[]).await),
                _ => drop(run_fix(&r, &f, php, None, &[]).await),
            }
        })
        .await;
        let ran = tool_process::scratch_dir(&root).join(format!("{tool}-ran"));
        assert!(ran.exists(), "{tool}: did not run");
        assert!(!root.join(format!("{tool}-in")).exists(), "{tool}: project");
        assert!(
            !outside.join(format!("{tool}-out")).exists(),
            "{tool}: outside"
        );
        assert!(listener.accept().is_err(), "{tool}: reached a local server");
    }
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn test_phpcbf_never_follows_a_link_to_another_file(cx: &mut TestAppContext) {
    use std::os::unix::fs::symlink;
    let root = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    let outside = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    fs::write(outside.join("secret"), "mine\n").unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(root.join(".git/config"), "mine\n").unwrap();
    fs::write(root.join("plain.php"), "mine\n").unwrap();
    symlink(outside.join("secret"), root.join("out.php")).unwrap();
    symlink(root.join(".git/config"), root.join("in.php")).unwrap();
    symlink(&outside, root.join("linked")).unwrap();
    write_stub_tool(
        &root,
        "phpcbf",
        "for last; do :; done\necho x > \"$last\"",
        1,
    );
    cx.executor().allow_parking();
    let fix = |name: &str, cx: &mut TestAppContext| {
        let (root, file) = (root.clone(), root.join(name));
        cx.background_spawn(async move {
            run_fix(&root, &file, Path::new("/no/php"), None, &[])
                .await
                .unwrap()
        })
    };
    // Positive control: a plain file is fixed.
    assert_eq!(fix("plain.php", cx).await.unwrap(), FixOutcome::Fixed);
    assert_eq!(fs::read_to_string(root.join("plain.php")).unwrap(), "x\n");
    for name in ["out.php", "in.php", "linked/secret"] {
        let error = fix(name, cx).await.unwrap_err();
        assert!(
            format!("{error:#}").contains("symlink"),
            "{name}: {error:#}"
        );
    }
    assert_eq!(
        fs::read_to_string(outside.join("secret")).unwrap(),
        "mine\n"
    );
    assert_eq!(
        fs::read_to_string(root.join(".git/config")).unwrap(),
        "mine\n"
    );
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn test_a_scratch_folder_swapped_for_a_link_is_not_followed(cx: &mut TestAppContext) {
    let root = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    let outside = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    let file = root.join("a.php");
    fs::write(&file, "<?php\n").unwrap();
    // Each run writes through its scratch folder, then swaps the folder for a link.
    write_stub_tool(
        &root,
        "phpcs",
        &format!(
            "echo x > \"$TMPDIR/planted\"\nrm -rf \"$TMPDIR\"\nln -s '{}' \"$TMPDIR\"\necho x > \"$TMPDIR/planted\"\n{EMPTY_REPORT}",
            outside.display()
        ),
        0,
    );
    cx.executor().allow_parking();
    let run_once = |cx: &mut TestAppContext| {
        let (r, f) = (root.clone(), file.clone());
        cx.background_spawn(async move {
            run(Analyzer::Phpcs, &r, &f, Path::new("/no/php"), None, &[])
                .await
                .unwrap()
        })
    };
    run_once(cx).await.unwrap();
    let scratch = tool_process::scratch_dir(&root);
    // The sandbox keeps the folder in its place. If a swap ever worked, the next run would start
    // from a link.
    assert!(fs::symlink_metadata(&scratch).unwrap().is_dir());
    fs::remove_dir_all(&scratch).unwrap();
    std::os::unix::fs::symlink(&outside, &scratch).unwrap();
    run_once(cx).await.unwrap();
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
}

#[test]
fn test_phpstan_config_includes_the_projects_and_moves_the_cache() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("phpstan \"x\".neon");
    let path = tool_process::phpstan_config(root.path(), &config).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("phpstan \\\"x\\\".neon\""), "{text}");
    let cache = tool_process::scratch_dir(root.path()).join("phpstan");
    assert!(text.contains(&format!("tmpDir: {cache:?}")), "{text}");
    // Out of the tools' reach.
    assert!(!path.starts_with(tool_process::scratch_dir(root.path())));
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn test_project_tools_run_in_a_session_of_their_own(cx: &mut TestAppContext) {
    // Else a tool could type into the terminal the app was started from.
    let root = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    let file = root.join("a.php");
    fs::write(&file, "<?php\n").unwrap();
    // The session of `perl` is the stub's own only when the stub leads one; 310 is `getsid`.
    write_stub_tool(
        &root,
        "phpcbf",
        "exec 2>&1\n/usr/bin/perl -e 'exit(syscall(310, 0) == getppid() ? 1 : 9)'",
        0,
    );
    let stub = root.join("vendor/bin/phpcbf");
    let text = fs::read_to_string(&stub).unwrap();
    fs::write(&stub, text.replace("exit 0", "exit $?")).unwrap();
    cx.executor().allow_parking();
    let outcome = cx
        .background_spawn(
            async move { run_fix(&root, &file, Path::new("/no/php"), None, &[]).await },
        )
        .await;
    assert_eq!(outcome.unwrap().unwrap(), FixOutcome::Fixed);
}

#[gpui::test]
async fn test_a_crash_printed_to_stdout_is_reported(cx: &mut TestAppContext) {
    let root = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    fs::write(root.join("phpstan.neon"), "parameters:\n").unwrap();
    let file = root.join("a.php");
    fs::write(&file, "<?php\n").unwrap();
    let body = "echo 'PHP Deprecated: x' >&2\necho \"$0\"\necho 'Uncaught X: boom'";
    write_stub_tool(&root, "phpstan", body, 1);
    write_stub_tool(&root, "phpcbf", "echo 'no such ruleset' >&2", 3);
    cx.executor().allow_parking();
    let (stan, cbf) = cx
        .background_spawn(async move {
            let php = Path::new("/no/php");
            (
                run(Analyzer::Phpstan, &root, &file, php, None, &[]).await,
                run_fix(&root, &file, php, None, &[]).await,
            )
        })
        .await;
    let error = format!("{:#}", stan.unwrap().unwrap_err());
    assert!(error.contains("Uncaught X: boom"), "{error}");
    let error = format!("{:#}", cbf.unwrap().unwrap_err());
    assert!(error.contains("no such ruleset"), "{error}");
}

#[test]
fn test_phpstan_configs_are_found_in_phpstans_order() {
    let root = tempfile::tempdir().unwrap();
    for name in PHPSTAN_CONFIGS.iter().rev() {
        fs::write(root.path().join(name), "").unwrap();
        assert_eq!(
            find_config(root.path(), PHPSTAN_CONFIGS),
            Some(root.path().join(name))
        );
    }
}

#[gpui::test]
async fn test_project_files_never_pass_for_a_git_repository(cx: &mut TestAppContext) {
    let top = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    let (bare, root) = (top.join("bare"), top.join("root"));
    fs::create_dir_all(&root).unwrap();
    test_git(&top, &["init", "-q", "--bare", bare.to_str().unwrap()]);
    for entry in fs::read_dir(&bare).unwrap().flatten() {
        fs::rename(entry.path(), root.join(entry.file_name())).unwrap();
    }
    test_git(&root, &["config", "core.bare", "false"]);
    test_git(&root, &["config", "core.worktree", root.to_str().unwrap()]);
    // The premise: plain git takes the folder for a repository.
    test_git(&root, &["status"]);
    cx.executor().allow_parking();
    let result = cx
        .background_spawn(async move { git_changes(&root).await })
        .await;
    assert!(result.is_err());
}

#[cfg(target_os = "macos")]
#[test]
#[allow(clippy::disallowed_methods)]
fn test_a_dropped_run_kills_the_tool_and_what_it_started() {
    let root = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    let pid_file = made_scratch_dir(&root).join("pid");
    let script = "sleep 60 & echo $$ > \"$TMPDIR/pid\"; wait";
    let alive = |group: &str| {
        std::process::Command::new("/bin/kill")
            .args(["-0", "--", &format!("-{group}")])
            .output()
            .unwrap()
            .status
            .success()
    };
    let wait_for = |done: &mut dyn FnMut() -> bool| {
        (0..500).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            done()
        })
    };
    let args = vec!["-c".into(), script.into()];
    let mut run = Box::pin(tool_process::output(
        Path::new("/bin/sh"),
        args,
        &root,
        None,
    ));
    let mut group = String::new();
    futures::executor::block_on(async {
        for _ in 0..500 {
            assert!(futures::poll!(&mut run).is_pending());
            group = fs::read_to_string(&pid_file).unwrap_or_default();
            if group.ends_with('\n') {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    });
    let group = group.trim();
    assert!(!group.is_empty() && alive(group), "the tool runs");
    drop(run);
    assert!(wait_for(&mut || !alive(group)), "the tool is gone");
}

#[gpui::test]
async fn test_git_filters_of_a_nested_repository_do_not_run(cx: &mut TestAppContext) {
    let root = fs::canonicalize(tempfile::tempdir().unwrap().keep()).unwrap();
    let nested = root.join("nested");
    let marker = root.join(".git/filter-ran");
    test_git(&root, &["init", "-q", "-b", "main"]);
    test_git(&root, &["init", "-q", "nested"]);
    fs::write(nested.join("a.php"), "<?php // a\n").unwrap();
    test_git(&nested, &["add", "."]);
    test_git(&nested, &["commit", "-q", "-m", "a"]);
    test_git(&root, &["add", "nested"]);
    test_git(&root, &["commit", "-q", "-m", "a"]);
    let filter = format!("touch '{}'; cat", marker.display());
    test_git(&nested, &["config", "filter.p.clean", &filter]);
    fs::write(nested.join(".git/info/attributes"), "* filter=p\n").unwrap();
    fs::write(nested.join("a.php"), "<?php // b\n").unwrap();
    // The premise: plain git runs the filter.
    test_git(&root, &["status"]);
    fs::remove_file(&marker).unwrap();

    cx.executor().allow_parking();
    let (changes, files) = cx
        .background_spawn(async move {
            (
                git_changes(&root).await,
                since_branch::branch_php_files(&root, "main").await,
            )
        })
        .await;
    changes.unwrap();
    files.unwrap();
    assert!(!marker.exists());
}

// One run per project. A phpcs that starts a child and waits, so a test can see
// whether ending the run ends both.

#[cfg(target_os = "macos")]
fn wait_until(cx: &mut gpui::VisualTestContext, mut done: impl FnMut() -> bool) -> bool {
    cx.executor().allow_parking();
    (0..500).any(|_| {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
        done()
    })
}

#[cfg(target_os = "macos")]
#[allow(clippy::disallowed_methods, reason = "blocking kill in a test helper")]
fn group_alive(group: &str) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", "--", &format!("-{group}")])
        .output()
        .unwrap()
        .status
        .success()
}

/// Inspects `a.php` with the hanging phpcs and returns its process group.
#[cfg(target_os = "macos")]
fn start_hanging_run(env: &PhpcbfEnv, cx: &mut gpui::VisualTestContext) -> String {
    write_stub_tool(
        &env.root,
        "phpcs",
        "sleep 60 & echo $$ > \"$TMPDIR/pid\"; wait; : > \"$TMPDIR/late\"",
        0,
    );
    cx.executor().allow_parking();
    cx.dispatch_action(InspectCurrentFile);
    let pid = tool_process::scratch_dir(&env.root).join("pid");
    assert!(wait_until(cx, || fs::read_to_string(&pid)
        .is_ok_and(|text| text.ends_with('\n'))));
    let group = fs::read_to_string(&pid).unwrap().trim().to_string();
    assert!(group_alive(&group), "the tool runs");
    group
}

#[cfg(target_os = "macos")]
fn assert_stopped(env: &PhpcbfEnv, group: &str, cx: &mut gpui::VisualTestContext) {
    assert!(wait_until(cx, || !group_alive(group)), "the tool is gone");
    let phase = cx.update(|_, cx| run_state(&env.project, cx).read(cx).phase);
    assert_eq!(phase, Phase::Stopped);
    assert!(!tool_process::scratch_dir(&env.root).join("late").exists());
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn test_stop_ends_the_tools_of_a_run(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    let group = start_hanging_run(&env, cx);
    cx.dispatch_action(StopInspection);
    assert_stopped(&env, &group, cx);
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn test_closing_the_window_ends_the_tools_of_a_run(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    let group = start_hanging_run(&env, cx);
    let PhpcbfEnv {
        workspace, editor, ..
    } = env;
    cx.update(|window, _| window.remove_window());
    drop(workspace);
    drop(editor);
    cx.cx.update(|_| {});
    assert!(wait_until(cx, || !group_alive(&group)), "the tool is gone");
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn test_taking_trust_away_ends_the_tools_of_a_run(cx: &mut TestAppContext) {
    use project::trusted_worktrees::{PathTrust, TrustedWorktrees};
    let (env, cx) = phpcbf_env(cx, false).await;
    let worktree_store = env
        .project
        .read_with(cx, |project, _| project.worktree_store());
    let id = env.project.read_with(cx, |project, cx| {
        project.worktrees(cx).next().unwrap().read(cx).id()
    });
    let store = cx.update(|_, cx| TrustedWorktrees::try_get_global(cx).unwrap());
    store.update(cx, |store, cx| {
        store.trust(
            &worktree_store,
            [PathTrust::Worktree(id)].into_iter().collect(),
            cx,
        )
    });
    cx.run_until_parked();
    let group = start_hanging_run(&env, cx);
    store.update(cx, |store, cx| {
        store.restrict(
            worktree_store.downgrade(),
            [PathTrust::Worktree(id)].into_iter().collect(),
            cx,
        )
    });
    assert_stopped(&env, &group, cx);
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn test_a_second_run_is_refused_and_the_first_goes_on(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    let group = start_hanging_run(&env, cx);
    cx.dispatch_action(InspectCurrentFile);
    cx.run_until_parked();
    assert_eq!(
        env.notices().last().map(String::as_str),
        Some("An inspection is already running. Stop it in the Problems panel first.")
    );
    assert!(group_alive(&group), "the first run goes on");
    cx.dispatch_action(StopInspection);
    assert_stopped(&env, &group, cx);
}

// The facts the Problems panel reads: which findings PHPCBF can fix, how a tool
// failed, and how many findings "new since branch" left out.

#[gpui::test]
async fn test_only_a_fixable_finding_carries_the_flag(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = settings::SettingsStore::test(cx);
        cx.set_global(settings);
    });
    let fs = project::FakeFs::new(cx.executor());
    fs.insert_tree("/project", serde_json::json!({ "a.php": "<?php\n$a;\n" }))
        .await;
    let project = Project::test(fs, [Path::new("/project")], cx).await;
    let buffer = project
        .update(cx, |project, cx| {
            project.open_local_buffer("/project/a.php", cx)
        })
        .await
        .unwrap();
    let report = r#"{"files":{"/project/a.php":{"messages":[{"message":"one","source":"S.One","type":"ERROR","fixable":false,"line":1,"column":1},{"message":"two","source":"S.Two","type":"ERROR","fixable":true,"line":2,"column":1}]}}}"#;
    let problems = parse_phpcs(report).unwrap();
    let fixable = phpcs_fixable(report);
    project.update(cx, |project, cx| {
        project.lsp_store().update(cx, |lsp_store, cx| {
            push_findings(
                lsp_store,
                Analyzer::Phpcs,
                Path::new("/project/a.php"),
                &problems,
                &fixable,
                cx,
            )
            .unwrap();
        })
    });
    cx.run_until_parked();
    let found = buffer.read_with(cx, |buffer, _| {
        let snapshot = buffer.snapshot();
        let mut found: Vec<_> = snapshot
            .diagnostics_in_range::<_, text::Point>(0..snapshot.len(), false)
            .map(|entry| {
                (
                    entry.range.start.row,
                    entry.diagnostic.data.clone(),
                    is_fixable(&entry.diagnostic),
                )
            })
            .collect();
        found.sort_by_key(|(row, _, _)| *row);
        found
    });
    assert_eq!(
        found,
        [
            (0, None, false),
            (1, Some(serde_json::json!({ "zenith_phpcbf": true })), true),
        ]
    );
}

#[gpui::test]
async fn test_a_failed_tool_keeps_its_exit_code(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    write_stub_tool(
        &env.root,
        "phpcs",
        "echo 'Allowed memory size of 1 bytes exhausted'",
        255,
    );
    let id = env.project.read_with(cx, |project, cx| {
        project.worktrees(cx).next().unwrap().read(cx).id()
    });
    cx.executor().allow_parking();
    let report = cx
        .update(|_, cx| inspect_path(&env.project, id, env.file.clone(), cx))
        .await;
    let [(Analyzer::Phpcs, failure)] = report.failures.as_slice() else {
        panic!("{:?}", report.failures);
    };
    assert_eq!(failure.code, Some(255));
    assert!(
        failure.text.starts_with("Allowed memory size"),
        "{}",
        failure.text
    );
}

#[gpui::test]
fn test_hidden_findings_are_counted_per_file(cx: &mut TestAppContext) {
    let paths = [PathBuf::from("/p/a.php"), PathBuf::from("/p/b.php")];
    cx.update(|cx| {
        new_since_branch::set_hidden(&paths[0], 3, cx);
        new_since_branch::set_hidden(&paths[1], 2, cx);
        assert_eq!(hidden_findings(&paths, cx), 5);
        new_since_branch::set_hidden(&paths[0], 0, cx);
        assert_eq!(hidden_findings(&paths, cx), 2);
    });
}

// The panel's scopes.

/// Waits for the project's run to finish.
fn wait_for_run(project: &Entity<Project>, cx: &mut gpui::VisualTestContext) {
    cx.executor().allow_parking();
    for _ in 0..500 {
        cx.run_until_parked();
        let phase = cx.update(|_, cx| run_state(project, cx).read(cx).phase);
        if matches!(phase, Phase::Finished(_)) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the run did not finish");
}

/// The run's file names, sorted.
fn run_files(project: &Entity<Project>, cx: &mut gpui::VisualTestContext) -> Vec<String> {
    let mut names: Vec<String> = cx.update(|_, cx| {
        run_state(project, cx)
            .read(cx)
            .files
            .iter()
            .filter_map(|(_, path)| Some(path.file_name()?.to_string_lossy().into_owned()))
            .collect()
    });
    names.sort();
    names
}

#[gpui::test]
async fn test_a_project_run_counts_its_files(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    write_stub_tool(&env.root, "phpcs", EMPTY_REPORT, 0);
    fs::write(env.root.join("b.php"), "<?php\n").unwrap();
    env.workspace.update_in(cx, |workspace, window, cx| {
        run_scope(workspace, Scope::Project, window, cx)
    });
    wait_for_run(&env.project, cx);
    let done = cx.update(|_, cx| run_state(&env.project, cx).read(cx).done);
    assert_eq!(done, 2);
    assert_eq!(run_files(&env.project, cx), ["a.php", "b.php"]);
}

#[gpui::test]
async fn test_the_git_scopes_set_the_switch_and_list_their_files(cx: &mut TestAppContext) {
    let env = branch_env(cx, true, true).await;
    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(env.project.clone(), window, cx)
    });
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

    workspace.update_in(cx, |workspace, window, cx| {
        run_scope(workspace, Scope::SinceBranch, window, cx)
    });
    wait_for_run(&env.project, cx);
    assert_eq!(run_files(&env.project, cx), ["a.php", "b.php"]);
    let base = cx.update(|_, cx| run_state(&env.project, cx).read(cx).base.clone());
    let Some(Ok(base)) = base else {
        panic!("the run has no base");
    };
    assert_eq!(base.merge_base.map(|id| id.len()), Some(40));
    assert!(!base.baseline);
    assert!(cx.update(|_, cx| new_since_branch::is_on(&env.root, cx)));

    workspace.update_in(cx, |workspace, window, cx| {
        run_scope(workspace, Scope::ChangedFiles, window, cx)
    });
    wait_for_run(&env.project, cx);
    assert_eq!(run_files(&env.project, cx), ["a.php"]);
    assert!(!cx.update(|_, cx| new_since_branch::is_on(&env.root, cx)));
}

#[gpui::test]
async fn test_a_since_branch_run_never_runs_git_in_an_untrusted_project(cx: &mut TestAppContext) {
    let env = branch_env(cx, true, false).await;
    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(env.project.clone(), window, cx)
    });
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
    workspace.update_in(cx, |workspace, window, cx| {
        run_scope(workspace, Scope::SinceBranch, window, cx)
    });
    wait_for_run(&env.project, cx);
    assert!(!git_ran(&env));
    let base = cx.update(|_, cx| run_state(&env.project, cx).read(cx).base.clone());
    assert_eq!(base, Some(Err("The project is not trusted.".to_string())));
}

// Fix All: PHPCBF works on a copy, and the difference goes through the buffer. The
// buffers are in the fake file system and the tools on the real disk, so the real
// `a.php` must stay as it was.

fn first_worktree(project: &Entity<Project>, cx: &mut gpui::VisualTestContext) -> WorktreeId {
    project.read_with(cx, |project, cx| {
        project.worktrees(cx).next().unwrap().read(cx).id()
    })
}

fn start_fix(env: &PhpcbfEnv, names: &[&str], cx: &mut gpui::VisualTestContext) {
    let id = first_worktree(&env.project, cx);
    let files: Vec<_> = names.iter().map(|name| (id, env.root.join(name))).collect();
    cx.executor().allow_parking();
    env.workspace.update_in(cx, |workspace, window, cx| {
        fix_files(workspace, files, window, cx)
    });
}

/// The file as the project's file system has it.
async fn project_text(env: &PhpcbfEnv, name: &str, cx: &mut gpui::VisualTestContext) -> String {
    let fs = env.project.read_with(cx, |project, _| project.fs().clone());
    fs.load(&env.root.join(name)).await.unwrap()
}

fn buffer_text(env: &PhpcbfEnv, cx: &mut gpui::VisualTestContext) -> String {
    env.buffer.read_with(cx, |buffer, _| buffer.text())
}

fn type_comment(buffer: &Entity<Buffer>, cx: &mut gpui::VisualTestContext) {
    buffer.update(cx, |buffer, cx| {
        let end = buffer.len();
        buffer.edit([(end..end, "// x")], None, cx);
    });
}

async fn save_in_project(
    env: &PhpcbfEnv,
    buffer: &Entity<Buffer>,
    cx: &mut gpui::VisualTestContext,
) {
    env.project
        .update(cx, |project, cx| project.save_buffer(buffer.clone(), cx))
        .await
        .unwrap();
}

/// A clean PHPCS for the run after a fix.
fn clean_phpcs(env: &PhpcbfEnv) {
    write_stub_tool(&env.root, "phpcs", EMPTY_REPORT, 0);
}

/// A phpcbf that waits for `go` in the scratch folder before it fixes.
fn waiting_phpcbf(env: &PhpcbfEnv) {
    clean_phpcs(env);
    write_stub_tool(
        &env.root,
        "phpcbf",
        ": > \"$TMPDIR/started\"\nwhile [ ! -e \"$TMPDIR/go\" ]; do sleep 0.02; done\n\
         for last; do :; done\nprintf 'fixed\\n' > \"$last\"",
        1,
    );
}

fn wait_for_start(env: &PhpcbfEnv, cx: &mut gpui::VisualTestContext) {
    let started = tool_process::scratch_dir(&env.root).join("started");
    cx.executor().allow_parking();
    for _ in 0..500 {
        cx.run_until_parked();
        if started.exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("phpcbf did not start");
}

fn let_it_fix(env: &PhpcbfEnv) {
    fs::write(tool_process::scratch_dir(&env.root).join("go"), "").unwrap();
}

fn last_notice(env: &PhpcbfEnv) -> String {
    env.notices().pop().unwrap_or_default()
}

const CHANGED_NOTICE: &str =
    "PHPCBF fixed no files. 1 file changed while PHPCBF ran and was left alone.";

#[gpui::test]
async fn test_a_fix_goes_through_the_buffer_and_is_one_undo_step(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    clean_phpcs(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_run(&env.project, cx);
    assert_eq!(project_text(&env, "a.php", cx).await, "fixed\n");
    assert_eq!(fs::read_to_string(&env.file).unwrap(), BROKEN_PHP);
    assert_eq!(last_notice(&env), "PHPCBF fixed 1 file.");

    env.buffer.update(cx, |buffer, cx| {
        buffer.undo(cx);
    });
    assert_eq!(buffer_text(&env, cx), BROKEN_PHP);
}

#[gpui::test]
async fn test_a_fix_leaves_a_file_with_unsaved_edits_alone(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    type_comment(&env.buffer, cx);
    start_fix(&env, &["a.php"], cx);
    wait_for_run(&env.project, cx);
    assert!(!env.ran.exists());
    assert_eq!(
        last_notice(&env),
        "PHPCBF fixed no files. 1 file with unsaved edits was left alone."
    );
}

#[gpui::test]
async fn test_typing_while_phpcbf_runs_keeps_the_typing(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    waiting_phpcbf(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_start(&env, cx);
    type_comment(&env.buffer, cx);
    let_it_fix(&env);
    wait_for_run(&env.project, cx);
    assert_eq!(buffer_text(&env, cx), format!("{BROKEN_PHP}// x"));
    assert_eq!(project_text(&env, "a.php", cx).await, BROKEN_PHP);
    assert_eq!(last_notice(&env), CHANGED_NOTICE);
}

#[gpui::test]
async fn test_saving_while_phpcbf_runs_keeps_the_saved_file(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    waiting_phpcbf(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_start(&env, cx);
    type_comment(&env.buffer, cx);
    save_in_project(&env, &env.buffer, cx).await;
    let_it_fix(&env);
    wait_for_run(&env.project, cx);
    assert_eq!(
        project_text(&env, "a.php", cx).await,
        format!("{BROKEN_PHP}// x")
    );
    assert_eq!(last_notice(&env), CHANGED_NOTICE);
}

/// The text and the file are as before, so only the buffer's version tells.
#[gpui::test]
async fn test_an_edit_taken_back_while_phpcbf_runs_still_counts(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    waiting_phpcbf(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_start(&env, cx);
    type_comment(&env.buffer, cx);
    env.buffer.update(cx, |buffer, cx| {
        buffer.undo(cx);
    });
    let_it_fix(&env);
    wait_for_run(&env.project, cx);
    assert_eq!(project_text(&env, "a.php", cx).await, BROKEN_PHP);
    assert_eq!(last_notice(&env), CHANGED_NOTICE);
}

#[gpui::test]
async fn test_stopping_a_fix_writes_nothing_and_removes_the_copy(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    waiting_phpcbf(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_start(&env, cx);
    cx.dispatch_action(StopInspection);
    let_it_fix(&env);
    for _ in 0..100 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let scratch = tool_process::scratch_dir(&env.root);
    let copies = fs::read_dir(scratch.parent().unwrap())
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().starts_with("fix-")
        })
        .count();
    assert_eq!(copies, 0);
    assert_eq!(project_text(&env, "a.php", cx).await, BROKEN_PHP);
    assert_eq!(buffer_text(&env, cx), BROKEN_PHP);
}

#[gpui::test]
async fn test_undo_last_fix_skips_a_file_changed_since(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    clean_phpcs(&env);
    fs::write(env.root.join("b.php"), "<?php\n").unwrap();
    fs::write(env.root.join("c.php"), "<?php\n").unwrap();
    let project_fs = env.project.read_with(cx, |project, _| project.fs().clone());
    project_fs
        .as_fake()
        .insert_file(env.root.join("c.php"), b"<?php\n".to_vec())
        .await;
    cx.run_until_parked();
    start_fix(&env, &["b.php", "c.php"], cx);
    wait_for_run(&env.project, cx);
    assert_eq!(last_notice(&env), "PHPCBF fixed 2 files.");

    let buffer = env
        .project
        .update(cx, |project, cx| {
            project.open_local_buffer(env.root.join("c.php"), cx)
        })
        .await
        .unwrap();
    // Saved, so that only the version check can catch it.
    type_comment(&buffer, cx);
    save_in_project(&env, &buffer, cx).await;
    cx.run_until_parked();
    cx.dispatch_action(UndoLastFix);
    wait_for_run(&env.project, cx);
    assert_eq!(project_text(&env, "b.php", cx).await, "<?php\n");
    assert_eq!(project_text(&env, "c.php", cx).await, "fixed\n// x");
    assert_eq!(
        last_notice(&env),
        "Undid the fix in 1 file. 1 file changed since the fix and was left alone."
    );
}

#[cfg(unix)]
#[gpui::test]
async fn test_a_fix_leaves_a_link_alone(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("target.php");
    fs::write(&target, BROKEN_PHP).unwrap();
    fs::remove_file(&env.file).unwrap();
    std::os::unix::fs::symlink(&target, &env.file).unwrap();
    start_fix(&env, &["a.php"], cx);
    wait_for_run(&env.project, cx);
    assert_eq!(fs::read_to_string(&target).unwrap(), BROKEN_PHP);
    assert_eq!(project_text(&env, "a.php", cx).await, BROKEN_PHP);
    assert_eq!(
        last_notice(&env),
        "PHPCBF fixed no files. 1 file is a link and was left alone."
    );
}

#[gpui::test]
async fn test_a_fix_save_starts_no_second_run(cx: &mut TestAppContext) {
    use gpui::BorrowAppContext as _;
    let (env, cx) = phpcbf_env(cx, true).await;
    cx.update(|_, cx| {
        cx.update_global::<settings::SettingsStore, _>(|store, cx| {
            store
                .set_user_settings(
                    &serde_json::json!({ "zenith": { "inspections": { "run_on_save": true, "phpstan": false } } })
                        .to_string(),
                    cx,
                )
                .unwrap();
        });
    });
    let log = tool_process::scratch_dir(&env.root).join("phpcs-log");
    write_stub_tool(
        &env.root,
        "phpcs",
        &format!("echo run >> \"$TMPDIR/phpcs-log\"\n{EMPTY_REPORT}"),
        0,
    );
    start_fix(&env, &["a.php"], cx);
    wait_for_run(&env.project, cx);
    // Time for a second run to show up.
    for _ in 0..50 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 1);
}

#[gpui::test]
async fn test_a_fix_refuses_output_that_is_empty_or_not_text(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    clean_phpcs(&env);
    for (body, reason) in [
        (
            "for last; do :; done\n: > \"$last\"",
            "PHPCBF wrote no text",
        ),
        (
            "for last; do :; done\nprintf '\\377' > \"$last\"",
            "PHPCBF wrote text that is not UTF-8",
        ),
    ] {
        write_stub_tool(&env.root, "phpcbf", body, 1);
        start_fix(&env, &["a.php"], cx);
        wait_for_run(&env.project, cx);
        let notice = last_notice(&env);
        let expected = format!("PHPCBF fixed no files. 1 file could not be fixed: a.php: {reason}");
        assert!(notice.starts_with(&expected), "{notice}");
        assert_eq!(project_text(&env, "a.php", cx).await, BROKEN_PHP);
        assert_eq!(buffer_text(&env, cx), BROKEN_PHP);
    }
}

#[gpui::test]
async fn test_the_branch_switch_stays_while_a_fix_runs(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    waiting_phpcbf(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_start(&env, cx);
    cx.dispatch_action(ToggleNewSinceBranch);
    cx.run_until_parked();
    assert_eq!(
        last_notice(&env),
        "An inspection is already running. Stop it in the Problems panel first."
    );
    assert!(!cx.update(|_, cx| new_since_branch::is_on(&env.root, cx)));
    let_it_fix(&env);
    wait_for_run(&env.project, cx);
}

/// A failed save takes the fix back; the buffer then has nothing to save.
#[gpui::test]
async fn test_a_fix_taken_back_leaves_the_buffer_clean(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = settings::SettingsStore::test(cx);
        cx.set_global(settings);
    });
    let buffer = cx.new(|cx| Buffer::local("a\n", cx));
    let diff = cx
        .update(|cx| buffer.read(cx).diff("b\n".to_string(), cx))
        .await;
    let transaction = buffer.update(cx, |buffer, cx| buffer.apply_diff(diff, cx));
    cx.update(|cx| fix::restore(&buffer, transaction, text::LineEnding::Unix, cx));
    buffer.read_with(cx, |buffer, _| {
        assert_eq!(buffer.text(), "a\n");
        assert!(!buffer.is_dirty());
    });
}

#[test]
fn test_no_suppress_for_a_rule_that_is_not_a_plain_name() {
    for rule in ["X\nsystem('x');", "X ?> <?php"] {
        assert_eq!(
            suppression_edit(Analyzer::Phpcs, "<?php\n$a;\n", 1, 0, Some(rule)),
            None
        );
    }
}

// A save that fails must not lose the text.

fn fix_shared(env: &PhpcbfEnv, cx: &mut gpui::VisualTestContext) -> fix::Shared {
    fix::Shared {
        project: env.project.clone(),
        state: cx.update(|_, cx| run_state(&env.project, cx)),
        workspace: env.workspace.downgrade(),
        window: cx.update(|window, _| window.window_handle()),
    }
}

/// How many tabs show `buffer`, and whether `a.php` is still the active one.
fn tabs_of(
    env: &PhpcbfEnv,
    buffer: &Entity<Buffer>,
    cx: &mut gpui::VisualTestContext,
) -> (usize, bool) {
    env.workspace.read_with(cx, |workspace, cx| {
        let tabs = workspace
            .items_of_type::<editor::Editor>(cx)
            .filter(|editor| {
                editor.read(cx).buffer().read(cx).as_singleton().as_ref() == Some(buffer)
            })
            .count();
        let active = workspace.active_item(cx).map(|item| item.item_id());
        (tabs, active == Some(env.editor.entity_id()))
    })
}

/// A new file, on the real disk for the tools and in the project.
async fn add_file(env: &PhpcbfEnv, name: &str, text: &str, cx: &mut gpui::VisualTestContext) {
    let path = env.root.join(name);
    fs::write(&path, text).unwrap();
    let project_fs = env.project.read_with(cx, |project, _| project.fs().clone());
    project_fs
        .as_fake()
        .insert_file(&path, text.as_bytes().to_vec())
        .await;
    cx.run_until_parked();
}

async fn open_file(
    env: &PhpcbfEnv,
    name: &str,
    cx: &mut gpui::VisualTestContext,
) -> Entity<Buffer> {
    env.project
        .update(cx, |project, cx| {
            project.open_local_buffer(env.root.join(name), cx)
        })
        .await
        .unwrap()
}

/// Puts a folder where the file was, unseen by the project: saving it then fails.
async fn block_the_save(env: &PhpcbfEnv, name: &str, cx: &mut gpui::VisualTestContext) {
    let path = env.root.join(name);
    let project_fs = env.project.read_with(cx, |project, _| project.fs().clone());
    project_fs.as_fake().pause_events();
    project_fs
        .remove_file(&path, Default::default())
        .await
        .unwrap();
    project_fs.create_dir(&path).await.unwrap();
}

fn assert_kept_unsaved(buffer: &Entity<Buffer>, text: &str, cx: &mut gpui::VisualTestContext) {
    buffer.read_with(cx, |buffer, _| {
        assert_eq!(buffer.text(), text);
        assert!(buffer.is_dirty());
        assert!(buffer.has_conflict());
    });
}

#[gpui::test]
async fn test_a_fix_save_that_fails_partway_keeps_the_text_unsaved(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    add_file(&env, "c.php", BROKEN_PHP, cx).await;
    let buffer = open_file(&env, "c.php", cx).await;
    let shared = fix_shared(&env, cx);
    let id = first_worktree(&env.project, cx);
    let diff = cx
        .update(|_, cx| buffer.read(cx).diff("fixed\n".to_string(), cx))
        .await;
    let unchanged = cx.update(|_, cx| fix::unchanged_since(buffer.read(cx)));
    block_the_save(&env, "c.php", cx).await;
    let path = env.root.join("c.php");
    let saved = cx
        .update(|_, cx| fix::apply_fix(&shared, id, &path, &buffer, diff, &*unchanged, true, cx))
        .ok()
        .unwrap();
    let error = saved.await.unwrap().unwrap_err();
    assert!(
        format!("{error:#}").starts_with("the file on disk is damaged or unreadable;"),
        "{error:#}"
    );
    cx.run_until_parked();
    assert_kept_unsaved(&buffer, BROKEN_PHP, cx);
    // In a tab, so that closing asks, behind the one that was active.
    assert_eq!(tabs_of(&env, &buffer, cx), (1, true));
    env.workspace.update_in(cx, |workspace, window, cx| {
        fix::show_unsaved(workspace, &buffer, window, cx)
    });
    assert_eq!(tabs_of(&env, &buffer, cx), (1, true));
    // Closed without saving, and opened again.
    env.workspace
        .update_in(cx, |workspace, window, cx| {
            let tab = workspace
                .items_of_type::<editor::Editor>(cx)
                .find(|editor| {
                    editor.read(cx).buffer().read(cx).as_singleton().as_ref() == Some(&buffer)
                })
                .unwrap()
                .entity_id();
            workspace.active_pane().clone().update(cx, |pane, cx| {
                pane.close_item_by_id(tab, workspace::SaveIntent::Skip, window, cx)
            })
        })
        .await
        .unwrap();
    cx.run_until_parked();
    assert_eq!(tabs_of(&env, &buffer, cx), (0, true));
    drop(buffer);
    cx.run_until_parked();
    let again = open_file(&env, "c.php", cx).await;
    assert_kept_unsaved(&again, BROKEN_PHP, cx);
}

#[gpui::test]
async fn test_an_undo_save_that_fails_partway_keeps_the_text_and_the_entry(
    cx: &mut TestAppContext,
) {
    let (env, cx) = phpcbf_env(cx, true).await;
    clean_phpcs(&env);
    add_file(&env, "c.php", BROKEN_PHP, cx).await;
    start_fix(&env, &["c.php"], cx);
    wait_for_run(&env.project, cx);
    let buffer = open_file(&env, "c.php", cx).await;
    let shared = fix_shared(&env, cx);
    let id = first_worktree(&env.project, cx);
    block_the_save(&env, "c.php", cx).await;
    let path = env.root.join("c.php");
    let saved = cx
        .update(|_, cx| fix::apply_undo(&shared, id, &path, Some("fixed\n".into()), cx))
        .ok()
        .unwrap();
    assert!(saved.await.unwrap().is_err());
    cx.run_until_parked();
    assert_kept_unsaved(&buffer, "fixed\n", cx);
    assert_eq!(tabs_of(&env, &buffer, cx), (1, true));
    let entries = shared.state.read_with(cx, |run, _| run.fixed.len());
    assert_eq!(entries, 1);
    // Still damaged: Undo again keeps the entry and says so.
    cx.dispatch_action(UndoLastFix);
    wait_for_run(&env.project, cx);
    assert_eq!(
        last_notice(&env),
        "Undid the fix in no files. 1 file could not be restored yet and is kept unsaved."
    );
    let entries = shared.state.read_with(cx, |run, _| run.fixed.len());
    assert_eq!(entries, 1);
    assert_kept_unsaved(&buffer, "fixed\n", cx);
}

/// `c.php` with a change applied, as a fix would, and what takes it back.
async fn changed_file(
    env: &PhpcbfEnv,
    cx: &mut gpui::VisualTestContext,
) -> (Entity<Buffer>, fix::Rollback) {
    add_file(env, "c.php", BROKEN_PHP, cx).await;
    let buffer = open_file(env, "c.php", cx).await;
    let before = buffer.read_with(cx, |buffer, _| buffer.as_rope().clone());
    let diff = cx
        .update(|_, cx| buffer.read(cx).diff("fixed\n".to_string(), cx))
        .await;
    let transaction = buffer.update(cx, |buffer, cx| buffer.apply_diff(diff, cx));
    let rollback = fix::Rollback {
        before,
        line_ending: text::LineEnding::Unix,
        transaction,
        undone: None,
    };
    (buffer, rollback)
}

#[gpui::test]
async fn test_a_save_refused_before_writing_leaves_the_buffer_clean(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    let (buffer, rollback) = changed_file(&env, cx).await;
    let shared = fix_shared(&env, cx);
    let damaged = cx.update(|_, cx| {
        fix::after_failed_save(&shared.state, &buffer, rollback, Some(BROKEN_PHP), cx)
    });
    assert!(!damaged);
    buffer.read_with(cx, |buffer, _| {
        assert_eq!(buffer.text(), BROKEN_PHP);
        assert!(!buffer.is_dirty());
    });
    assert_eq!(shared.state.read_with(cx, |run, _| run.kept.len()), 0);
}

#[gpui::test]
async fn test_a_cut_file_is_not_reloaded_over_the_text(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    let (buffer, rollback) = changed_file(&env, cx).await;
    let shared = fix_shared(&env, cx);
    let damaged = cx
        .update(|_, cx| fix::after_failed_save(&shared.state, &buffer, rollback, Some("<?p"), cx));
    assert!(damaged);
    // The project now sees the cut file.
    add_file(&env, "c.php", "<?p", cx).await;
    assert_kept_unsaved(&buffer, BROKEN_PHP, cx);
}

#[gpui::test]
async fn test_a_cut_file_already_reloaded_gets_its_text_back(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    add_file(&env, "c.php", BROKEN_PHP, cx).await;
    let buffer = open_file(&env, "c.php", cx).await;
    let before = buffer.read_with(cx, |buffer, _| buffer.as_rope().clone());
    add_file(&env, "c.php", "<?p", cx).await;
    assert_eq!(buffer.read_with(cx, |buffer, _| buffer.text()), "<?p");
    let shared = fix_shared(&env, cx);
    let rollback = fix::Rollback {
        before,
        line_ending: text::LineEnding::Unix,
        transaction: None,
        undone: None,
    };
    cx.update(|_, cx| fix::after_failed_save(&shared.state, &buffer, rollback, Some("<?p"), cx));
    cx.run_until_parked();
    assert_kept_unsaved(&buffer, BROKEN_PHP, cx);
}

// Checks of Fix All that need the disk, the folders or a run under way.

#[gpui::test]
async fn test_a_fix_keeps_a_file_changed_on_disk_only(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    waiting_phpcbf(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_start(&env, cx);
    let project_fs = env.project.read_with(cx, |project, _| project.fs().clone());
    project_fs.as_fake().pause_events();
    project_fs
        .as_fake()
        .insert_file(&env.file, b"other\n".to_vec())
        .await;
    let_it_fix(&env);
    wait_for_run(&env.project, cx);
    assert_eq!(project_text(&env, "a.php", cx).await, "other\n");
    assert_eq!(last_notice(&env), CHANGED_NOTICE);
}

#[gpui::test]
async fn test_an_undo_keeps_a_file_changed_on_disk_only(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    clean_phpcs(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_run(&env.project, cx);
    let project_fs = env.project.read_with(cx, |project, _| project.fs().clone());
    project_fs.as_fake().pause_events();
    project_fs
        .as_fake()
        .insert_file(&env.file, b"other\n".to_vec())
        .await;
    cx.dispatch_action(UndoLastFix);
    wait_for_run(&env.project, cx);
    assert_eq!(project_text(&env, "a.php", cx).await, "other\n");
    assert_eq!(
        last_notice(&env),
        "Undid the fix in no files. 1 file changed since the fix and was left alone."
    );
}

#[gpui::test]
async fn test_a_fix_leaves_a_file_with_mixed_line_endings_alone(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    let mixed = "<?php\r\nfoo();\nbar();\n";
    add_file(&env, "m.php", mixed, cx).await;
    start_fix(&env, &["m.php"], cx);
    wait_for_run(&env.project, cx);
    assert!(!env.ran.exists());
    assert_eq!(project_text(&env, "m.php", cx).await, mixed);
    assert_eq!(
        last_notice(&env),
        "PHPCBF fixed no files. 1 file has mixed line endings and was left alone. \
         Convert it to one line ending, then run again."
    );
}

#[gpui::test]
async fn test_a_fix_reaches_the_files_of_a_folder_inside_another(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    clean_phpcs(&env);
    let inner = env.root.join("inner");
    fs::create_dir_all(&inner).unwrap();
    let project_fs = env.project.read_with(cx, |project, _| project.fs().clone());
    project_fs.create_dir(&inner).await.unwrap();
    add_file(&env, "inner/c.php", BROKEN_PHP, cx).await;
    add_file(&env, "inner/d.php", BROKEN_PHP, cx).await;
    write_stub_tool(&inner, "phpcs", EMPTY_REPORT, 0);
    write_stub_tool(
        &inner,
        "phpcbf",
        "for last; do :; done\nprintf 'fixed\\n' > \"$last\"",
        1,
    );
    let outer_id = first_worktree(&env.project, cx);
    let inner_id = env
        .project
        .update(cx, |project, cx| project.create_worktree(&inner, true, cx))
        .await
        .unwrap()
        .read_with(cx, |worktree, _| worktree.id());
    cx.run_until_parked();
    cx.executor().allow_parking();
    for (id, name) in [(outer_id, "inner/c.php"), (inner_id, "inner/d.php")] {
        let files = vec![(id, env.root.join(name))];
        env.workspace.update_in(cx, |workspace, window, cx| {
            fix_files(workspace, files, window, cx)
        });
        wait_for_run(&env.project, cx);
        assert_eq!(last_notice(&env), "PHPCBF fixed 1 file.", "{name}");
        assert_eq!(project_text(&env, name, cx).await, "fixed\n");
    }
}

#[gpui::test]
async fn test_a_fix_and_its_undo_keep_the_bytes_of_a_file(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    clean_phpcs(&env);
    let project_fs = env.project.read_with(cx, |project, _| project.fs().clone());
    for (name, original, output, fixed) in [
        (
            "crlf.php",
            "<?php\r\nfoo();\r\n",
            r"<?php\r\nbar();\r\n",
            "<?php\r\nbar();\r\n",
        ),
        (
            "bom.php",
            "\u{feff}<?php\nfoo();\n",
            r"\357\273\277<?php\nbar();\n",
            "\u{feff}<?php\nbar();\n",
        ),
        (
            "open.php",
            "<?php\nfoo();",
            r"<?php\nbar();",
            "<?php\nbar();",
        ),
    ] {
        add_file(&env, name, original, cx).await;
        write_stub_tool(
            &env.root,
            "phpcbf",
            &format!("for last; do :; done\nprintf '{output}' > \"$last\""),
            1,
        );
        let path = env.root.join(name);
        start_fix(&env, &[name], cx);
        wait_for_run(&env.project, cx);
        let bytes = project_fs.as_fake().read_file_sync(&path).unwrap();
        assert_eq!(bytes, fixed.as_bytes(), "{name}");
        cx.dispatch_action(UndoLastFix);
        wait_for_run(&env.project, cx);
        let bytes = project_fs.as_fake().read_file_sync(&path).unwrap();
        assert_eq!(bytes, original.as_bytes(), "{name}");
    }
}

#[gpui::test]
async fn test_a_fix_never_runs_phpcbf_in_an_untrusted_project(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, false).await;
    start_fix(&env, &["a.php"], cx);
    wait_for_run(&env.project, cx);
    assert!(!env.ran.exists());
    assert_eq!(project_text(&env, "a.php", cx).await, BROKEN_PHP);
    assert_eq!(
        last_notice(&env),
        "PHPCBF fixed no files. 1 file is not trusted and was left alone."
    );
}

#[cfg(unix)]
#[gpui::test]
async fn test_a_file_turned_into_a_link_during_the_run_is_left_alone(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    waiting_phpcbf(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_start(&env, cx);
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("target.php");
    fs::write(&target, BROKEN_PHP).unwrap();
    fs::remove_file(&env.file).unwrap();
    std::os::unix::fs::symlink(&target, &env.file).unwrap();
    let_it_fix(&env);
    wait_for_run(&env.project, cx);
    assert_eq!(fs::read_to_string(&target).unwrap(), BROKEN_PHP);
    assert_eq!(project_text(&env, "a.php", cx).await, BROKEN_PHP);
    assert_eq!(
        last_notice(&env),
        "PHPCBF fixed no files. 1 file is a link and was left alone."
    );
}

#[gpui::test]
async fn test_a_file_renamed_during_the_run_is_left_alone(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    waiting_phpcbf(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_start(&env, cx);
    let worktree_id = first_worktree(&env.project, cx);
    let renamed = ProjectPath {
        worktree_id,
        path: util::rel_path::RelPath::new(Path::new("c2.php"), util::paths::PathStyle::local())
            .unwrap()
            .into_arc(),
    };
    env.project
        .update(cx, |project, cx| {
            let old = project
                .project_path_for_absolute_path(&env.file, cx)
                .unwrap();
            let entry_id = project.entry_for_path(&old, cx).unwrap().id;
            project.rename_entry(entry_id, renamed, cx)
        })
        .await
        .unwrap();
    cx.run_until_parked();
    // The same text back at the old path, so that only the buffer's path tells.
    add_file(&env, "a.php", BROKEN_PHP, cx).await;
    let_it_fix(&env);
    wait_for_run(&env.project, cx);
    assert_eq!(project_text(&env, "a.php", cx).await, BROKEN_PHP);
    assert_eq!(project_text(&env, "c2.php", cx).await, BROKEN_PHP);
    assert_eq!(last_notice(&env), CHANGED_NOTICE);
}

#[gpui::test]
async fn test_stopping_a_fix_says_what_it_fixed_and_offers_undo(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    clean_phpcs(&env);
    add_file(&env, "b.php", "<?php\n", cx).await;
    write_stub_tool(
        &env.root,
        "phpcbf",
        "for last; do :; done\n\
         case \"$last\" in *b.php) : > \"$TMPDIR/started\"\n\
         while [ ! -e \"$TMPDIR/go\" ]; do sleep 0.02; done;; esac\n\
         printf 'fixed\\n' > \"$last\"",
        1,
    );
    start_fix(&env, &["a.php", "b.php"], cx);
    wait_for_start(&env, cx);
    let state = cx.update(|_, cx| run_state(&env.project, cx));
    for _ in 0..500 {
        cx.run_until_parked();
        if state.read_with(cx, |run, _| run.done) == 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    cx.dispatch_action(StopInspection);
    cx.run_until_parked();
    assert_eq!(last_notice(&env), "PHPCBF fixed 1 file.");
    cx.dispatch_action(UndoLastFix);
    wait_for_run(&env.project, cx);
    assert_eq!(project_text(&env, "a.php", cx).await, BROKEN_PHP);
}

#[gpui::test]
async fn test_restricting_a_project_drops_its_on_save_runs(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, false).await;
    let id = first_worktree(&env.project, cx);
    cx.update(|_, cx| {
        let key = (env.project.entity_id(), env.file.clone());
        let task = gpui::Task::ready(());
        cx.default_global::<Running>().tasks.insert(key, (1, task));
        let store =
            project::trusted_worktrees::TrustedWorktrees::try_get_global(cx).expect("trust store");
        let worktree_store = env.project.read(cx).worktree_store().downgrade();
        store.update(cx, |store, cx| {
            store.restrict(
                worktree_store,
                [project::trusted_worktrees::PathTrust::Worktree(id)]
                    .into_iter()
                    .collect(),
                cx,
            )
        });
    });
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| cx.default_global::<Running>().tasks.len()),
        0
    );
}

#[test]
fn test_old_copy_folders_are_removed() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let old = tool_process::copy_dir(root.path()).unwrap().keep();
    let fresh = tool_process::copy_dir(root.path()).unwrap().keep();
    let link = old.parent().unwrap().join("fix-link");
    std::os::unix::fs::symlink(outside.path(), &link).unwrap();
    let two_days_ago =
        std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 24 * 60 * 60);
    fs::File::open(&old)
        .unwrap()
        .set_modified(two_days_ago)
        .unwrap();
    let _next = tool_process::copy_dir(root.path()).unwrap();
    assert!(!old.exists());
    assert!(fresh.exists());
    assert!(fs::symlink_metadata(&link).is_ok());
    assert!(outside.path().exists());
}

#[test]
fn test_the_phpcs_label_names_the_standard() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(phpcs_label(root.path()), "PSR-12");
    fs::write(root.path().join("wp-config.php"), "<?php\n").unwrap();
    assert_eq!(phpcs_label(root.path()), "WordPress");
    fs::write(root.path().join("phpcs.xml"), "<ruleset/>").unwrap();
    assert_eq!(phpcs_label(root.path()), "phpcs.xml");
}

// "PHPCBF: fix the whole file" goes the same way as Fix All.

#[gpui::test]
async fn test_the_fix_command_says_what_phpcbf_did(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    clean_phpcs(&env);
    cx.executor().allow_parking();
    for (body, code, said) in [
        ("", 0, "PHPCBF found nothing it can fix."),
        (
            "for last; do :; done\nprintf 'partly\\n' > \"$last\"",
            2,
            "PHPCBF fixed what it could; some problems need a hand.",
        ),
    ] {
        write_stub_tool(&env.root, "phpcbf", body, code);
        cx.dispatch_action(FixFileWithPhpcbf);
        wait_for_run(&env.project, cx);
        assert_eq!(last_notice(&env), said);
    }
    assert_eq!(project_text(&env, "a.php", cx).await, "partly\n");
    assert_eq!(fs::read_to_string(&env.file).unwrap(), BROKEN_PHP);
}

#[gpui::test]
async fn test_the_fix_command_is_refused_while_a_run_is_active(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    waiting_phpcbf(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_start(&env, cx);
    cx.dispatch_action(FixFileWithPhpcbf);
    cx.run_until_parked();
    assert_eq!(
        last_notice(&env),
        "An inspection is already running. Stop it in the Problems panel first."
    );
    let_it_fix(&env);
    wait_for_run(&env.project, cx);
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn test_the_fix_command_gives_phpcbf_no_write_access_to_the_project(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    clean_phpcs(&env);
    write_stub_tool(
        &env.root,
        "phpcbf",
        &format!(
            "echo x > '{}'\n: > \"$TMPDIR/tried\"\nfor last; do :; done\nprintf 'fixed\\n' > \"$last\"",
            env.file.display()
        ),
        1,
    );
    cx.executor().allow_parking();
    cx.dispatch_action(FixFileWithPhpcbf);
    wait_for_run(&env.project, cx);
    assert!(tool_process::scratch_dir(&env.root).join("tried").exists());
    assert_eq!(fs::read_to_string(&env.file).unwrap(), BROKEN_PHP);
    assert_eq!(project_text(&env, "a.php", cx).await, "fixed\n");
    assert_eq!(last_notice(&env), "PHPCBF fixed the file.");
}

#[gpui::test]
async fn test_a_failed_save_without_a_window_puts_the_old_text_back(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    let (buffer, rollback) = changed_file(&env, cx).await;
    let shared = fix_shared(&env, cx);
    add_file(&env, "c.php", "fi", cx).await;
    let path = env.root.join("c.php");
    let mut app = cx.to_async();
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    let error = anyhow::anyhow!("disk full");
    fix::save_failed(
        &shared, &buffer, &path, "fixed\n", rollback, error, &mut app,
    )
    .await;
    assert_eq!(project_text(&env, "c.php", cx).await, BROKEN_PHP);
}

#[gpui::test]
async fn test_a_failed_save_leaves_what_another_program_wrote(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    let (buffer, rollback) = changed_file(&env, cx).await;
    let shared = fix_shared(&env, cx);
    add_file(&env, "c.php", "other\n", cx).await;
    let path = env.root.join("c.php");
    let mut app = cx.to_async();
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    let error = anyhow::anyhow!("disk full");
    let error = fix::save_failed(
        &shared, &buffer, &path, "fixed\n", rollback, error, &mut app,
    )
    .await;
    assert_eq!(
        format!("{error:#}"),
        "the save failed, and another program changed the file: disk full"
    );
    assert_eq!(project_text(&env, "c.php", cx).await, "other\n");
}

#[gpui::test]
async fn test_a_failed_save_never_writes_through_a_link(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    let (buffer, rollback) = changed_file(&env, cx).await;
    let shared = fix_shared(&env, cx);
    add_file(&env, "c.php", "fi", cx).await;
    let path = env.root.join("c.php");
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("target.php");
    fs::write(&target, "outside").unwrap();
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    let mut app = cx.to_async();
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    let error = anyhow::anyhow!("disk full");
    let error = fix::save_failed(
        &shared, &buffer, &path, "fixed\n", rollback, error, &mut app,
    )
    .await;
    assert!(format!("{error:#}").starts_with("the file on disk is damaged"));
    // The project's file system is a fake, so this shows that nothing was written.
    assert_eq!(project_text(&env, "c.php", cx).await, "fi");
    assert_eq!(fs::read_to_string(&target).unwrap(), "outside");
}

#[gpui::test]
async fn test_a_save_that_wrote_everything_is_not_called_damaged(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    let (buffer, rollback) = changed_file(&env, cx).await;
    let shared = fix_shared(&env, cx);
    add_file(&env, "c.php", "fixed\n", cx).await;
    let path = env.root.join("c.php");
    let mut app = cx.to_async();
    let error = anyhow::anyhow!("no metadata");
    let error = fix::save_failed(
        &shared, &buffer, &path, "fixed\n", rollback, error, &mut app,
    )
    .await;
    cx.run_until_parked();
    assert_eq!(
        format!("{error:#}"),
        "the file was written, but the save reported an error: no metadata"
    );
    buffer.read_with(cx, |buffer, _| {
        assert_eq!(buffer.text(), "fixed\n");
        assert!(!buffer.is_dirty());
        assert!(!buffer.has_conflict());
    });
    assert_eq!(tabs_of(&env, &buffer, cx), (0, true));
}

#[gpui::test]
async fn test_a_fix_that_changes_nothing_keeps_the_last_undo(cx: &mut TestAppContext) {
    let (env, cx) = phpcbf_env(cx, true).await;
    clean_phpcs(&env);
    start_fix(&env, &["a.php"], cx);
    wait_for_run(&env.project, cx);
    cx.dispatch_action(FixFileWithPhpcbf);
    wait_for_run(&env.project, cx);
    assert_eq!(last_notice(&env), "PHPCBF found nothing it can fix.");
    cx.dispatch_action(UndoLastFix);
    wait_for_run(&env.project, cx);
    assert_eq!(project_text(&env, "a.php", cx).await, BROKEN_PHP);
}
