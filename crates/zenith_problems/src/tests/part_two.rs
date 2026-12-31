//! Board 32, part two: the load limit, the run controls, the banners and the quick fixes.

use super::*;
use gpui::Modifiers;
use std::{path::PathBuf, time::Duration};
use zenith_inspections::{Analyzer, Base, Failure, Job, Phase, Scope};

const PHP: &str = "<?php\n$a;\n$b;\n$c;\n$d;\n$e;\n$f;\n$g;\n$h;\n$i;\n$j;\n$k;\n";

/// [`fixture`] with inspections switched on, which has to happen before the window.
async fn inspecting(
    cx: &mut TestAppContext,
    trust_store: bool,
) -> (Fixture, &mut VisualTestContext) {
    let app_state = cx.update(|cx| {
        let app_state = AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
        if trust_store {
            project::trusted_worktrees::init(Default::default(), cx);
        }
        zenith_inspections::init(cx);
        init(cx);
        app_state
    });
    app_state
        .fs
        .as_fake()
        .insert_tree("/p", json!({ "a.php": PHP, "b.php": PHP, "c.php": PHP }))
        .await;
    let project = if trust_store {
        Project::test_with_worktree_trust(app_state.fs.clone(), ["/p".as_ref()], cx).await
    } else {
        Project::test(app_state.fs.clone(), ["/p".as_ref()], cx).await
    };
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
    let panel = workspace.read_with(cx, |workspace, cx| workspace.panel::<ProblemsPanel>(cx));
    let fixture = Fixture {
        project,
        workspace,
        panel: panel.expect("panel is registered"),
    };
    set_ui_font_16(cx);
    cx.update(|_, cx| cx.set_global(workspace::dock::RailsActive));
    (fixture, cx)
}

/// `count` PHPCS errors on a.php, the first fixable when asked.
fn publish_phpcs(fixture: &Fixture, cx: &mut VisualTestContext, count: u32, fixable: bool) {
    let diagnostics = (0..count)
        .map(|ix| {
            let mut found = diagnostic(ix + 1, 0, lsp::DiagnosticSeverity::ERROR, "bad");
            found.source = Some("phpcs".into());
            found.code = Some(lsp::NumberOrString::String("Squiz.Foo".into()));
            found.data = (fixable && ix == 0).then(|| json!({ "zenith_phpcbf": true }));
            found
        })
        .collect();
    let lsp_store = fixture
        .project
        .read_with(cx, |project, _| project.lsp_store());
    lsp_store.update(cx, |lsp_store, cx| {
        lsp_store
            .update_diagnostics(
                Analyzer::Phpcs.server_id(),
                lsp::PublishDiagnosticsParams {
                    uri: lsp::Uri::from_file_path("/p/a.php").unwrap(),
                    diagnostics,
                    version: None,
                },
                None,
                DiagnosticSourceKind::Pushed,
                &[],
                cx,
            )
            .unwrap();
    });
    cx.run_until_parked();
}

fn run_of(fixture: &Fixture, cx: &mut VisualTestContext) -> Entity<InspectionRun> {
    cx.update(|_, cx| zenith_inspections::run_state(&fixture.project, cx))
}

/// Starts a run of `files` PHP files without any tool.
fn begin(run: &Entity<InspectionRun>, cx: &mut VisualTestContext, scope: Scope, files: usize) {
    run.update(cx, |run, cx| {
        run.job = Job::Inspect;
        run.scope = Some(scope);
        run.phase = Phase::Listing;
        let worktree = project::WorktreeId::from_usize(0);
        let files = (0..files)
            .map(|n| (worktree, PathBuf::from(format!("/p/{n}.php"))))
            .collect();
        run.begin(files, cx);
    });
    cx.run_until_parked();
}

fn alert_labels(cx: &mut VisualTestContext) -> Vec<String> {
    draw_a11y(cx);
    cx.update(|window, _| {
        let update = window.last_a11y_tree_update().expect("a tree");
        update
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::Alert)
            .filter_map(|(_, node)| node.label().map(ToString::to_string))
            .collect()
    })
}

#[gpui::test]
async fn a_burst_of_diagnostics_costs_two_loads(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(cx).await;
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Project);
    fixture.panel.update(cx, |panel, _| panel.opened.clear());
    for n in 0..50 {
        let message = format!("bad {n}");
        publish(
            &fixture,
            cx,
            "/p/b.rs",
            vec![diagnostic(0, 3, lsp::DiagnosticSeverity::ERROR, &message)],
        );
    }
    cx.executor().advance_clock(Duration::from_millis(250));
    cx.run_until_parked();
    let opened: Vec<String> = fixture.panel.read_with(cx, |panel, _| {
        panel
            .opened
            .iter()
            .map(|path| path.path.as_unix_str().to_string())
            .collect()
    });
    assert_eq!(opened, ["b.rs", "b.rs"]);
    assert_eq!(
        texts(&fixture, cx),
        ["a.rs (1)", "error: bad x:2", "b.rs (1)", "error: bad 49:1"]
    );
}

#[gpui::test]
async fn the_run_controls_are_laid_out_as_on_board_32(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    let mut bounds = |selector: &'static str| cx.debug_bounds(selector).expect(selector);
    let order = [
        "zenith-problems-scope",
        "zenith-problems-analyzers",
        "zenith-problems-run",
        "zenith-problems-stop",
        "zenith-problems-fix",
        "zenith-problems-group",
    ]
    .map(&mut bounds);
    for pair in order.windows(2) {
        assert_eq!(pair[1].left() - pair[0].right(), px(6.));
    }
    for control in &order[2..5] {
        assert_eq!(control.size.height, px(24.));
    }
    assert_eq!(
        bounds("zenith-problems-run-button-icon").size.width,
        px(13.)
    );
}

#[gpui::test]
async fn tab_walks_the_run_controls_in_the_boards_order(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    publish_phpcs(&fixture, cx, 1, true);
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Project);
    load_keymaps(cx);
    let mut walk = Vec::new();
    for _ in 0..10 {
        cx.simulate_keystrokes("tab");
        walk.push(match focused(&fixture, cx) {
            "toolbar" => focused_label(cx),
            other => other.to_string(),
        });
    }
    assert_eq!(
        walk,
        [
            "Scope",
            "Analyzers",
            "Run",
            "Fix All (this scope)",
            "Group by",
            "Errors: 1",
            "Warnings: 0",
            "Weak warnings",
            "filter",
            "list"
        ]
    );
}

#[gpui::test]
async fn focus_moves_to_stop_and_back_to_run(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    fixture.panel.update_in(cx, |panel, window, cx| {
        window.focus(&panel.run_focus, cx);
    });
    assert_eq!(focused_label(cx), "Run");
    let run = run_of(&fixture, cx);
    begin(&run, cx, Scope::Project, 2);
    assert_eq!(focused_label(cx), "Stop");
    run.update(cx, |run, cx| run.finish(cx));
    cx.run_until_parked();
    assert_eq!(focused_label(cx), "Run");
}

#[gpui::test]
async fn a_long_run_is_announced_five_times(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    let run = run_of(&fixture, cx);
    begin(&run, cx, Scope::Project, 240);
    let mut heard = Vec::<String>::new();
    let hear = |heard: &mut Vec<String>, cx: &mut VisualTestContext| {
        for label in status_labels(cx) {
            if label.starts_with("Insp") && heard.last() != Some(&label) {
                heard.push(label);
            }
        }
    };
    hear(&mut heard, cx);
    for _ in 0..240 {
        run.update(cx, |run, cx| run.file_done(cx));
        hear(&mut heard, cx);
    }
    assert_eq!(
        heard,
        [
            "Inspecting 240 files.",
            "Inspected 60 of 240 files.",
            "Inspected 120 of 240 files.",
            "Inspected 180 of 240 files."
        ]
    );
    run.update(cx, |run, cx| run.finish(cx));
    cx.run_until_parked();
    hear(&mut heard, cx);
    assert_eq!(heard.len(), 5);
    assert_eq!(
        heard.last().map(String::as_str),
        Some("Inspection finished. 0 problems in 240 files.")
    );
}

#[gpui::test]
async fn the_since_branch_banner_is_the_boards(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    publish_phpcs(&fixture, cx, 10, false);
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Since);
    let worktree = fixture.project.read_with(cx, |project, cx| {
        let worktree = project.worktrees(cx).next().expect("a worktree");
        worktree.read(cx).id()
    });
    cx.update(|_, cx| zenith_inspections::set_hidden_findings("/p/a.php".as_ref(), 23, cx));
    let run = run_of(&fixture, cx);
    run.update(cx, |run, cx| {
        run.job = Job::Inspect;
        run.scope = Some(Scope::SinceBranch);
        run.base = Some(Ok(Base {
            name: "main".into(),
            merge_base: Some("4c91f0a000000000000000000000000000000000".into()),
            baseline: false,
        }));
        run.phase = Phase::Listing;
        run.begin(vec![(worktree, PathBuf::from("/p/a.php"))], cx);
        run.finish(cx);
    });
    cx.run_until_parked();
    let banner = "New since branch: 10 problems on lines changed since main (merge base \
                  4c91f0a). 23 older problems hidden.";
    let labels = status_labels(cx);
    assert!(labels.iter().any(|label| label == banner), "{labels:?}");
}

/// The half about git not running is in `zenith_inspections`, which can see what ran.
#[gpui::test]
async fn an_untrusted_project_shows_the_trust_banner(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, true).await;
    cx.executor().allow_parking();
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Since);
    let run = cx.debug_bounds("zenith-problems-run").expect("Run");
    cx.simulate_click(run.center(), Modifiers::none());
    cx.run_until_parked();
    let banner = "Branch comparison is off. This project is not trusted, so git is not run.";
    let labels = alert_labels(cx);
    assert!(labels.iter().any(|label| label == banner), "{labels:?}");
}

#[gpui::test]
async fn alt_enter_opens_the_quick_fixes_of_a_problem_row(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    publish_phpcs(&fixture, cx, 1, true);
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Project);
    load_keymaps(cx);
    let entries = [
        "MENU_ITEM-Fix this file with PHPCBF",
        "MENU_ITEM-Add // phpcs:ignore Squiz.Foo",
        "MENU_ITEM-Jump to source",
    ];
    cx.simulate_keystrokes("down down alt-enter");
    settle(cx);
    for entry in entries {
        assert!(cx.debug_bounds(entry).is_some(), "{entry}");
    }
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_keystrokes("up alt-enter");
    settle(cx);
    assert!(
        fixture
            .panel
            .read_with(cx, |panel, _| panel.quick_fixes.is_none())
    );
}

/// PHPCS errors on `path`, one on each 0-based row, the first fixable when asked.
fn publish_at(
    fixture: &Fixture,
    cx: &mut VisualTestContext,
    path: &str,
    rows: &[u32],
    fixable: bool,
) {
    let diagnostics = rows
        .iter()
        .enumerate()
        .map(|(ix, row)| {
            let mut found = diagnostic(*row, 1, lsp::DiagnosticSeverity::ERROR, "bad");
            found.source = Some("phpcs".into());
            found.code = Some(lsp::NumberOrString::String("Squiz.Foo".into()));
            found.data = (fixable && ix == 0).then(|| json!({ "zenith_phpcbf": true }));
            found
        })
        .collect();
    let lsp_store = fixture
        .project
        .read_with(cx, |project, _| project.lsp_store());
    lsp_store.update(cx, |lsp_store, cx| {
        lsp_store
            .update_diagnostics(
                Analyzer::Phpcs.server_id(),
                lsp::PublishDiagnosticsParams {
                    uri: lsp::Uri::from_file_path(path).unwrap(),
                    diagnostics,
                    version: None,
                },
                None,
                DiagnosticSourceKind::Pushed,
                &[],
                cx,
            )
            .unwrap();
    });
    cx.run_until_parked();
}

/// A run of `scope` over a.php, started and ended.
fn finished_run(fixture: &Fixture, cx: &mut VisualTestContext, scope: Scope, failed: bool) {
    let worktree = fixture.project.read_with(cx, |project, cx| {
        let worktree = project.worktrees(cx).next().expect("a worktree");
        worktree.read(cx).id()
    });
    let run = run_of(fixture, cx);
    run.update(cx, |run, cx| {
        run.job = Job::Inspect;
        run.scope = Some(scope);
        run.base = (scope == Scope::SinceBranch).then(|| {
            Ok(Base {
                name: "main".into(),
                merge_base: None,
                baseline: false,
            })
        });
        run.phase = Phase::Listing;
        run.begin(vec![(worktree, PathBuf::from("/p/a.php"))], cx);
        let failure = failed.then(|| Failure {
            code: Some(3),
            text: "boom".into(),
        });
        run.analyzers = vec![(Analyzer::Phpstan, failure)];
        run.finish(cx);
    });
    cx.run_until_parked();
}

fn buffer_of(fixture: &Fixture, cx: &mut VisualTestContext) -> Entity<language::Buffer> {
    let editor = fixture
        .workspace
        .read_with(cx, |workspace, cx| workspace.active_item_as::<Editor>(cx))
        .expect("the file is open");
    editor.read_with(cx, |editor, cx| {
        editor.buffer().read(cx).as_singleton().expect("one buffer")
    })
}

fn suppress_row(fixture: &Fixture, cx: &mut VisualTestContext, ix: usize) {
    fixture.panel.update_in(cx, |panel, window, cx| {
        let target = panel.target(ix).expect("a problem row");
        panel.suppress(target, Analyzer::Phpcs, window, cx);
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(250));
    cx.run_until_parked();
}

fn text_of(buffer: &Entity<language::Buffer>, cx: &mut VisualTestContext) -> String {
    buffer.read_with(cx, |buffer, _| buffer.text())
}

#[gpui::test]
async fn suppressing_one_finding_leaves_the_rows_on_their_findings(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    publish_at(&fixture, cx, "/p/a.php", &[1, 5, 6], false);
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Project);
    suppress_row(&fixture, cx, 1);
    suppress_row(&fixture, cx, 3);
    let buffer = buffer_of(&fixture, cx);
    assert_eq!(
        text_of(&buffer, cx),
        "<?php\n// phpcs:ignore Squiz.Foo\n$a;\n$b;\n$c;\n$d;\n$e;\n// phpcs:ignore Squiz.Foo\n\
         $f;\n$g;\n$h;\n$i;\n$j;\n$k;\n"
    );
}

#[gpui::test]
async fn suppressing_two_neighbours_comments_each(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    publish_at(&fixture, cx, "/p/a.php", &[1, 2], false);
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Project);
    suppress_row(&fixture, cx, 1);
    suppress_row(&fixture, cx, 2);
    let buffer = buffer_of(&fixture, cx);
    assert_eq!(
        text_of(&buffer, cx),
        "<?php\n// phpcs:ignore Squiz.Foo\n$a;\n// phpcs:ignore Squiz.Foo\n$b;\n$c;\n$d;\n$e;\n\
         $f;\n$g;\n$h;\n$i;\n$j;\n$k;\n"
    );
}

#[gpui::test]
async fn an_unsaved_line_shift_moves_the_jump_and_the_comment(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    publish_at(&fixture, cx, "/p/a.php", &[1], false);
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Project);
    fixture
        .panel
        .update_in(cx, |panel, window, cx| panel.activate(1, window, cx));
    cx.run_until_parked();
    let buffer = buffer_of(&fixture, cx);
    buffer.update(cx, |buffer, cx| {
        buffer.edit([(6..6, "\n\n")], None, cx);
    });
    fixture
        .panel
        .update_in(cx, |panel, window, cx| panel.activate(1, window, cx));
    cx.run_until_parked();
    let editor = fixture
        .workspace
        .read_with(cx, |workspace, cx| workspace.active_item_as::<Editor>(cx))
        .expect("the file is open");
    let head = editor.update(cx, |editor, cx| {
        let snapshot = editor.display_snapshot(cx);
        editor.selections.newest::<Point>(&snapshot).head()
    });
    assert_eq!(head, Point::new(3, 1));
    suppress_row(&fixture, cx, 1);
    assert_eq!(
        text_of(&buffer, cx),
        "<?php\n\n\n// phpcs:ignore Squiz.Foo\n$a;\n$b;\n$c;\n$d;\n$e;\n$f;\n$g;\n$h;\n$i;\n\
         $j;\n$k;\n"
    );
}

#[gpui::test]
async fn one_git_scopes_run_empties_the_other(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    let ran = |cx: &mut VisualTestContext| {
        fixture.panel.read_with(cx, |panel, _| {
            [panel.git_runs[0].ran, panel.git_runs[1].ran]
        })
    };
    finished_run(&fixture, cx, Scope::SinceBranch, false);
    finished_run(&fixture, cx, Scope::ChangedFiles, false);
    assert_eq!(ran(cx), [false, true]);
    finished_run(&fixture, cx, Scope::SinceBranch, false);
    assert_eq!(ran(cx), [true, false]);
}

#[gpui::test]
async fn a_closed_panels_git_scope_badge_follows_the_diagnostics(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    publish_at(&fixture, cx, "/p/a.php", &[1, 2, 3], false);
    // Not among the run's files, so never counted.
    publish_at(&fixture, cx, "/p/b.php", &[1], false);
    open_panel(&fixture, cx);
    finished_run(&fixture, cx, Scope::ChangedFiles, false);
    set_tab(&fixture, cx, Tab::Changed);
    assert_eq!(badge(&fixture, cx), Some("3".into()));
    fixture.workspace.update_in(cx, |workspace, window, cx| {
        workspace.close_panel::<ProblemsPanel>(window, cx)
    });
    cx.run_until_parked();
    fixture.panel.update(cx, |panel, _| panel.opened.clear());
    publish_at(&fixture, cx, "/p/a.php", &[], false);
    assert_eq!(badge(&fixture, cx), None);
    publish_at(&fixture, cx, "/p/a.php", &[1, 2], false);
    assert_eq!(badge(&fixture, cx), Some("2".into()));
    fixture.panel.read_with(cx, |panel, _| {
        assert!(!panel.active);
        assert!(panel.opened.is_empty());
    });
}

#[gpui::test]
async fn show_all_leaves_the_switch_off(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    cx.executor().allow_parking();
    open_panel(&fixture, cx);
    let show_all = |cx: &mut VisualTestContext| {
        fixture
            .panel
            .update_in(cx, |panel, window, cx| panel.show_all(window, cx));
        cx.run_until_parked();
    };
    let toggle = |cx: &mut VisualTestContext| {
        cx.dispatch_action(zenith_inspections::ToggleNewSinceBranch);
        cx.run_until_parked();
    };
    let on = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| zenith_inspections::is_since_branch_on(&fixture.project, cx))
    };
    show_all(cx);
    assert!(!on(cx));
    toggle(cx);
    assert!(on(cx));
    show_all(cx);
    assert!(!on(cx));
    show_all(cx);
    assert!(!on(cx));
    // Off by the palette: the button must not turn it on again.
    toggle(cx);
    toggle(cx);
    show_all(cx);
    assert!(!on(cx));
}

#[gpui::test]
async fn a_scope_that_is_loading_says_so_and_takes_no_other_rows(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    publish_at(&fixture, cx, "/p/a.php", &[1], false);
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Since);
    fixture.panel.update(cx, |panel, cx| {
        panel.set_tab(Tab::Project, cx);
        assert_eq!(panel.empty_text(), "Loading\u{2026}");
        panel.set_tab(Tab::Since, cx);
    });
    cx.run_until_parked();
    assert_eq!(texts(&fixture, cx), Vec::<String>::new());
    set_tab(&fixture, cx, Tab::Project);
    assert_eq!(texts(&fixture, cx), ["a.php (1)", "error: bad:2"]);
}

#[gpui::test]
async fn a_failed_git_run_gives_a_reason_and_names_the_analyzer(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Since);
    finished_run(&fixture, cx, Scope::SinceBranch, true);
    let labels = status_labels(cx);
    for expected in [
        "The last run had errors. Run it again.",
        "Inspection finished. 0 problems in 1 file. PHPStan failed.",
    ] {
        assert!(labels.iter().any(|label| label == expected), "{labels:?}");
    }
}

#[gpui::test]
async fn the_count_so_far_leaves_out_old_findings(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    publish_at(&fixture, cx, "/p/a.php", &[1, 2, 3], false);
    open_panel(&fixture, cx);
    let worktree = fixture.project.read_with(cx, |project, cx| {
        let worktree = project.worktrees(cx).next().expect("a worktree");
        worktree.read(cx).id()
    });
    let run = run_of(&fixture, cx);
    run.update(cx, |run, cx| {
        run.job = Job::Inspect;
        run.scope = Some(Scope::Project);
        run.phase = Phase::Listing;
        run.begin(vec![(worktree, PathBuf::from("/p/a.php"))], cx);
    });
    cx.run_until_parked();
    let found = |cx: &mut VisualTestContext| fixture.panel.read_with(cx, |panel, _| panel.found);
    assert_eq!(found(cx), 0);
    publish_at(&fixture, cx, "/p/a.php", &[1, 2], false);
    run.update(cx, |run, cx| run.file_done(cx));
    cx.run_until_parked();
    assert_eq!(found(cx), 2);
}

#[gpui::test]
async fn hidden_older_problems_are_told_outside_the_git_scopes(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    cx.update(|_, cx| zenith_inspections::set_hidden_findings("/p/a.php".as_ref(), 23, cx));
    finished_run(&fixture, cx, Scope::SinceBranch, false);
    finished_run(&fixture, cx, Scope::ChangedFiles, false);
    set_tab(&fixture, cx, Tab::Project);
    let banner = "Older problems are hidden. 23 older problems hidden.";
    let labels = status_labels(cx);
    assert!(labels.iter().any(|label| label == banner), "{labels:?}");
}

#[gpui::test]
async fn a_new_hidden_count_alone_updates_the_banner(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    open_file(&fixture, cx, "/p/a.php").await;
    cx.update(|_, cx| zenith_inspections::set_hidden_findings("/p/a.php".as_ref(), 3, cx));
    cx.run_until_parked();
    let hidden = fixture.panel.read_with(cx, |panel, _| panel.older_hidden);
    assert_eq!(hidden, 3);
}

#[gpui::test]
async fn alt_enter_fixes_the_menus_file_after_its_row_is_gone(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    cx.executor().allow_parking();
    publish_at(&fixture, cx, "/p/a.php", &[1], true);
    publish_at(&fixture, cx, "/p/b.php", &[1], true);
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Project);
    load_keymaps(cx);
    cx.simulate_keystrokes("down down alt-enter");
    settle(cx);
    publish_at(&fixture, cx, "/p/a.php", &[], false);
    cx.executor().advance_clock(Duration::from_millis(250));
    settle(cx);
    assert_eq!(texts(&fixture, cx), ["b.php (1)", "error: bad:2"]);
    cx.simulate_keystrokes("alt-enter");
    cx.executor().advance_clock(Duration::from_millis(50));
    settle(cx);
    let fixed = fixture.panel.read_with(cx, |panel, _| panel.fixed.clone());
    assert_eq!(fixed, [[PathBuf::from("/p/a.php")]]);
}

#[gpui::test]
async fn what_changed_during_a_fix_is_not_counted_by_the_next_run(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    let worktree = fixture.project.read_with(cx, |project, cx| {
        let worktree = project.worktrees(cx).next().expect("a worktree");
        worktree.read(cx).id()
    });
    let run = run_of(&fixture, cx);
    let start = |job: Job, cx: &mut VisualTestContext| {
        run.update(cx, |run, cx| {
            run.job = job;
            run.scope = Some(Scope::Project);
            run.phase = Phase::Listing;
            run.begin(vec![(worktree, PathBuf::from("/p/a.php"))], cx);
        });
        cx.run_until_parked();
    };
    start(Job::Fix, cx);
    publish_at(&fixture, cx, "/p/a.php", &[1, 2], false);
    run.update(cx, |run, cx| run.finish(cx));
    cx.run_until_parked();
    start(Job::Inspect, cx);
    let found = fixture.panel.read_with(cx, |panel, _| panel.found);
    assert_eq!(found, 0);
}

#[gpui::test]
async fn fix_all_from_the_palette_only_shows_a_closed_panel(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    cx.executor().allow_parking();
    publish_at(&fixture, cx, "/p/a.php", &[1], true);
    open_file(&fixture, cx, "/p/a.php").await;
    cx.dispatch_action(FixAll);
    cx.run_until_parked();
    fixture.panel.read_with(cx, |panel, _| {
        assert!(panel.active);
        assert!(panel.fixed.is_empty());
    });
}

#[gpui::test]
async fn a_stopped_git_run_keeps_its_reason_after_another_run(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Since);
    let run = run_of(&fixture, cx);
    begin(&run, cx, Scope::SinceBranch, 1);
    run.update(cx, |run, cx| run.stop(cx));
    cx.run_until_parked();
    finished_run(&fixture, cx, Scope::CurrentFile, false);
    let expected = "The last run was stopped. Run it again.";
    let labels = status_labels(cx);
    assert!(labels.iter().any(|label| label == expected), "{labels:?}");
}

#[gpui::test]
async fn a_branch_name_cannot_reorder_the_banner(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Since);
    let run = run_of(&fixture, cx);
    run.update(cx, |run, cx| {
        run.job = Job::Inspect;
        run.scope = Some(Scope::SinceBranch);
        run.base = Some(Ok(Base {
            name: "ma\u{202e}in".into(),
            merge_base: None,
            baseline: false,
        }));
        run.phase = Phase::Listing;
        let worktree = project::WorktreeId::from_usize(0);
        run.begin(vec![(worktree, PathBuf::from("/p/a.php"))], cx);
        run.finish(cx);
    });
    cx.run_until_parked();
    let banner = "New since branch: 0 problems on lines changed since ma\\u{202e}in. 0 older \
                  problems hidden.";
    let labels = status_labels(cx);
    assert!(labels.iter().any(|label| label == banner), "{labels:?}");
}

#[gpui::test]
async fn trust_clears_the_trust_banner(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, true).await;
    cx.executor().allow_parking();
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Since);
    let run = cx.debug_bounds("zenith-problems-run").expect("Run");
    cx.simulate_click(run.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(alert_labels(cx).len(), 1);
    let project = fixture.project.clone();
    cx.update(|_, cx| {
        let store = project.read(cx).worktree_store();
        let worktree = project.read(cx).worktrees(cx).next().expect("a worktree");
        let trusted = project::trusted_worktrees::PathTrust::Worktree(worktree.read(cx).id());
        project::trusted_worktrees::TrustedWorktrees::try_get_global(cx)
            .expect("the trust store")
            .update(cx, |trust, cx| {
                trust.trust(&store, [trusted].into_iter().collect(), cx)
            });
    });
    cx.run_until_parked();
    assert_eq!(alert_labels(cx), Vec::<String>::new());
}

#[gpui::test]
async fn the_analyzers_menu_learns_the_phpcs_standard(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    let label = fixture
        .panel
        .read_with(cx, |panel, _| panel.phpcs_label.clone());
    assert_eq!(label.as_deref(), Some("PSR-12"));
}

#[gpui::test]
async fn listing_fixing_and_an_early_stop_are_announced(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    let run = run_of(&fixture, cx);
    let heard = |cx: &mut VisualTestContext, expected: &str| {
        cx.run_until_parked();
        let labels = status_labels(cx);
        assert!(labels.iter().any(|label| label == expected), "{labels:?}");
    };
    run.update(cx, |run, cx| {
        run.job = Job::Inspect;
        run.phase = Phase::Listing;
        cx.notify();
    });
    heard(cx, "Finding files.");
    run.update(cx, |run, cx| run.stop(cx));
    heard(cx, "Stopped.");
    run.update(cx, |run, cx| {
        run.job = Job::Fix;
        run.phase = Phase::Listing;
        let worktree = project::WorktreeId::from_usize(0);
        let files = (0..12)
            .map(|n| (worktree, PathBuf::from(format!("/p/{n}.php"))))
            .collect();
        run.begin(files, cx);
    });
    heard(cx, "Fixing 12 files.");
}

#[gpui::test]
async fn a_narrow_panel_wraps_the_toolbar(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    open_panel(&fixture, cx);
    cx.simulate_resize(gpui::size(px(500.), px(600.)));
    settle(cx);
    for selector in [
        "zenith-problems-scope",
        "zenith-problems-run",
        "zenith-problems-fix",
        "zenith-problems-group",
        "zenith-problems-filter",
    ] {
        let control = cx.debug_bounds(selector).expect(selector);
        assert!(control.right() <= px(500.), "{selector}: {control:?}");
    }
}

#[gpui::test]
async fn fix_all_from_the_palette_takes_the_fixable_files_only(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    cx.executor().allow_parking();
    publish_at(&fixture, cx, "/p/a.php", &[1], true);
    publish_at(&fixture, cx, "/p/b.php", &[1], false);
    publish_at(&fixture, cx, "/p/c.php", &[1], true);
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Project);
    cx.dispatch_action(FixAll);
    cx.run_until_parked();
    let fixed = fixture.panel.read_with(cx, |panel, _| panel.fixed.clone());
    assert_eq!(
        fixed,
        [[PathBuf::from("/p/a.php"), PathBuf::from("/p/c.php")]]
    );
}

#[gpui::test]
async fn alt_enter_twice_fixes_the_file(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    cx.executor().allow_parking();
    publish_at(&fixture, cx, "/p/a.php", &[1], true);
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Project);
    load_keymaps(cx);
    cx.simulate_keystrokes("down down alt-enter");
    settle(cx);
    cx.simulate_keystrokes("alt-enter");
    cx.executor().advance_clock(Duration::from_millis(50));
    settle(cx);
    let fixed = fixture.panel.read_with(cx, |panel, _| panel.fixed.clone());
    assert_eq!(fixed, [[PathBuf::from("/p/a.php")]]);
    assert!(
        fixture
            .panel
            .read_with(cx, |panel, _| panel.quick_fixes.is_none())
    );
}

#[gpui::test]
async fn a_new_file_without_a_path_is_an_open_file(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(cx).await;
    open_panel(&fixture, cx);
    assert_eq!(status_labels(cx), ["No file is open."]);
    fixture.workspace.update_in(cx, |workspace, window, cx| {
        let buffer = cx.new(|cx| language::Buffer::local("", cx));
        let editor = cx.new(|cx| Editor::for_buffer(buffer, None, window, cx));
        workspace.add_item_to_active_pane(Box::new(editor), None, true, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(status_labels(cx), ["No problems in this file."]);
}

#[gpui::test]
async fn a_closed_quick_fix_menu_leaves_nothing_to_fix(cx: &mut TestAppContext) {
    let (fixture, cx) = inspecting(cx, false).await;
    cx.executor().allow_parking();
    publish_at(&fixture, cx, "/p/a.php", &[1], true);
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Project);
    load_keymaps(cx);
    cx.simulate_keystrokes("down down alt-enter");
    settle(cx);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(
        fixture
            .panel
            .read_with(cx, |panel, _| panel.quick_fixes.is_none())
    );
    cx.dispatch_action(FixFromQuickFixes);
    settle(cx);
    let fixed = fixture.panel.read_with(cx, |panel, _| panel.fixed.clone());
    assert_eq!(fixed, Vec::<Vec<PathBuf>>::new());
}

#[gpui::test]
async fn without_inspections_a_row_has_no_quick_fixes(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(cx).await;
    open_panel(&fixture, cx);
    set_tab(&fixture, cx, Tab::Project);
    load_keymaps(cx);
    cx.simulate_keystrokes("down down alt-enter");
    settle(cx);
    assert!(cx.debug_bounds("MENU_ITEM-Jump to source").is_none());
}
