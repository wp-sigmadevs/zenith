//! Tells PHPantom where Zenith's WordPress stubs are, so a theme or plugin opened without
//! WordPress itself does not show `add_action` and the rest as unknown. The folder is the copy
//! the WordPress tools install; it is sent to the running server as
//! `{"stubs":{"path":…}}`, and nothing is written into the project.
//!
//! What a stub folder declares wins over the project's own code, so nothing is sent when the
//! project or one of the user's libraries brings WordPress or its stubs, nor when a folder
//! directly in the project does or is a Laravel app.

use crate::{
    MAX_CHILD_PROJECTS, Profile, ProjectKind, detect_project, is_laravel_root, managed_root,
    project_child_dirs,
};
use gpui::{App, AppContext as _, Entity};
use language::LanguageServerName;
use lsp::LanguageServerId;
use project::{Project, WorktreeId};
use std::path::{Path, PathBuf};
use util::ResultExt as _;

/// Where Composer puts the stubs, in a project and in Zenith's tools alike.
const STUBS_PACKAGE: &str = "vendor/php-stubs/wordpress-stubs";

/// The stub folder for the project at `root`: `None` unless it is a WordPress theme, plugin or
/// site without WordPress or its stubs, or a folder of those with no Laravel app, WordPress or
/// stubs among its direct folders, no library folder holds WordPress, and Zenith's copy is
/// installed. Reads the disk.
fn stubs_for(root: &Path, libraries: &[String], home: &Path) -> Option<PathBuf> {
    let children = project_child_dirs(root);
    if detect_project(root) != ProjectKind::WordPress
        // WordPress wins the detection over Laravel, and the stubs would still hide the app.
        || is_laravel_root(root)
        || brings_wordpress(root)
        // The list stops here, so a folder past it may be any of these.
        || children.len() >= MAX_CHILD_PROJECTS
        || children
            .iter()
            .any(|child| brings_wordpress(child) || is_laravel_root(child))
        || libraries
            .iter()
            .any(|library| holds_wordpress(Path::new(library)))
    {
        return None;
    }
    installed_stubs(home)
}

/// Whether `dir` has WordPress itself or its stubs package.
fn brings_wordpress(dir: &Path) -> bool {
    dir.join("wp-includes").exists() || dir.join(STUBS_PACKAGE).exists()
}

fn holds_wordpress(library: &Path) -> bool {
    library
        .components()
        .any(|part| part.as_os_str() == "wp-includes")
        || (library.is_absolute() && library.join("wp-includes").exists())
}

/// The stub folder in Zenith's own tools folder, when it is a real folder there: a link on the
/// way to it would hand PHPantom whatever it points at as the meaning of WordPress.
fn installed_stubs(home: &Path) -> Option<PathBuf> {
    // Without a `HOME` the path would be relative to whatever folder the process is in.
    if !home.is_absolute() {
        return None;
    }
    let tools = managed_root(home);
    let relative = Path::new(Profile::WordPress.dir_name()).join(STUBS_PACKAGE);
    let folder = tools.join(&relative);
    let real = std::fs::canonicalize(&folder).ok()?;
    let expected = std::fs::canonicalize(&tools).ok()?.join(&relative);
    (real == expected && real.is_dir()).then_some(folder)
}

#[cfg(test)]
thread_local! {
    /// Replaces `HOME` for the stub lookup (per test thread).
    static TEST_HOME: std::cell::RefCell<Option<PathBuf>> = Default::default();
}

fn tools_home() -> PathBuf {
    #[cfg(test)]
    if let Some(home) = TEST_HOME.with(|home| home.borrow().clone()) {
        return home;
    }
    crate::home_dir()
}

/// Sends the stub folder to the server `server_id`, when it is a PHPantom of a local project
/// that needs it.
pub(crate) fn send(
    project: &Entity<Project>,
    server_id: LanguageServerId,
    name: &LanguageServerName,
    worktree_id: WorktreeId,
    cx: &mut App,
) {
    let project = project.read(cx);
    if name.0 != crate::php_config::PHPANTOM_SERVER || !project.is_local() {
        return;
    }
    let Some(worktree) = project.worktree_for_id(worktree_id, cx) else {
        return;
    };
    let lsp_store = project.lsp_store().downgrade();
    let root = worktree.read(cx).abs_path();
    let libraries = zenith_external_libraries::added_library_paths(cx);
    let home = tools_home();
    cx.spawn(async move |cx| {
        let folder = cx
            .background_spawn(async move { stubs_for(&root, &libraries, &home) })
            .await;
        let Some(path) = folder.as_deref().and_then(Path::to_str) else {
            return;
        };
        // Gone when the server stopped, or the window closed, during the lookup.
        let Some(server) = lsp_store
            .read_with(cx, |store, _| store.language_server_for_id(server_id))
            .ok()
            .flatten()
        else {
            return;
        };
        server
            .notify::<lsp::notification::DidChangeConfiguration>(
                lsp::DidChangeConfigurationParams {
                    settings: serde_json::json!({ "stubs": { "path": path } }),
                },
            )
            .log_err();
    })
    .detach();
}

/// [`send`] to every server already running: the stubs may have been installed after they
/// started.
pub(crate) fn send_to_running(project: &Entity<Project>, cx: &mut App) {
    let servers: Vec<_> = project
        .read(cx)
        .language_server_statuses(cx)
        .filter_map(|(server_id, status)| Some((server_id, status.name.clone(), status.worktree?)))
        .collect();
    for (server_id, name, worktree_id) in servers {
        send(project, server_id, &name, worktree_id, cx);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::{TEST_HOME, stubs_for};
    use crate::Installing;
    use futures::{FutureExt as _, StreamExt as _};
    use gpui::{TestAppContext, VisualTestContext};
    use language::{FakeLspAdapter, Language, LanguageConfig, LanguageMatcher};
    use project::Project;
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::Arc,
    };

    const INSTALLED: &str =
        ".local/share/zenith/tools/php/wordpress/vendor/php-stubs/wordpress-stubs";
    const THEME: &str = "/*\nTheme Name: Mine\n*/";

    fn write(root: &Path, file: &str, text: &str) {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn install_stubs(home: &Path) -> PathBuf {
        let folder = home.join(INSTALLED);
        write(&folder, "wordpress-stubs.php", "<?php\nclass wpdb {}\n");
        folder
    }

    /// A theme folder, and a home with the stubs installed.
    fn theme_and_home() -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
        let theme = tempfile::tempdir().unwrap();
        write(theme.path(), "style.css", THEME);
        let home = tempfile::tempdir().unwrap();
        let stubs = install_stubs(home.path());
        (theme, home, stubs)
    }

    #[test]
    fn test_a_theme_gets_the_installed_stub_folder() {
        let (theme, home, stubs) = theme_and_home();
        assert_eq!(stubs_for(theme.path(), &[], home.path()), Some(stubs));
    }

    #[test]
    fn test_a_folder_with_wordpress_itself_gets_no_stubs() {
        let (theme, home, _) = theme_and_home();
        fs::create_dir(theme.path().join("wp-includes")).unwrap();
        assert_eq!(stubs_for(theme.path(), &[], home.path()), None);
    }

    #[test]
    fn test_a_folder_with_its_own_stubs_package_gets_no_stubs() {
        let (theme, home, _) = theme_and_home();
        fs::create_dir_all(theme.path().join("vendor/php-stubs/wordpress-stubs")).unwrap();
        assert_eq!(stubs_for(theme.path(), &[], home.path()), None);
    }

    #[test]
    fn test_a_library_with_wordpress_means_no_stubs() {
        let (theme, home, stubs) = theme_and_home();
        let named = ["/x/wp-includes".to_string()];
        assert_eq!(stubs_for(theme.path(), &named, home.path()), None);

        let core = tempfile::tempdir().unwrap();
        fs::create_dir(core.path().join("wp-includes")).unwrap();
        let holding = [core.path().to_str().unwrap().to_string()];
        assert_eq!(stubs_for(theme.path(), &holding, home.path()), None);

        let other = ["/x/woocommerce".to_string()];
        assert_eq!(stubs_for(theme.path(), &other, home.path()), Some(stubs));
    }

    #[test]
    fn test_a_laravel_folder_gets_no_stubs() {
        let (_, home, _) = theme_and_home();
        let laravel = tempfile::tempdir().unwrap();
        write(laravel.path(), "artisan", "#!/usr/bin/env php");
        write(
            laravel.path(),
            "composer.json",
            r#"{"require": {"laravel/framework": "^11.0"}}"#,
        );
        assert_eq!(stubs_for(laravel.path(), &[], home.path()), None);
    }

    /// A folder holding a plugin and, next to it, whatever `file` makes of `other`.
    fn plugin_and(file: &str, text: &str) -> tempfile::TempDir {
        let work = tempfile::tempdir().unwrap();
        write(
            work.path(),
            "plugin/plugin.php",
            "<?php\n/* Plugin Name: Mine */",
        );
        write(work.path(), file, text);
        work
    }

    #[test]
    fn test_a_parent_of_a_plugin_and_a_laravel_app_gets_no_stubs() {
        let (_, home, _) = theme_and_home();
        let work = plugin_and(
            "app/composer.json",
            r#"{"require": {"laravel/framework": "^11.0"}}"#,
        );
        write(work.path(), "app/artisan", "#!/usr/bin/env php");
        assert_eq!(stubs_for(work.path(), &[], home.path()), None);
    }

    #[test]
    fn test_a_parent_of_a_folder_with_its_own_stubs_or_wordpress_gets_no_stubs() {
        let (_, home, _) = theme_and_home();
        for file in [
            "other/vendor/php-stubs/wordpress-stubs/wordpress-stubs.php",
            "site/wp-includes/version.php",
        ] {
            let work = plugin_and(file, "<?php\n");
            assert_eq!(stubs_for(work.path(), &[], home.path()), None, "{file}");
        }
    }

    #[test]
    fn test_a_parent_with_more_folders_than_are_looked_at_gets_no_stubs() {
        let (_, home, _) = theme_and_home();
        let work = tempfile::tempdir().unwrap();
        for index in 0..65 {
            let file = format!("p{index}/plugin.php");
            write(work.path(), &file, "<?php\n/* Plugin Name: Mine */");
        }
        assert_eq!(stubs_for(work.path(), &[], home.path()), None);
    }

    #[test]
    fn test_a_root_that_is_laravel_and_wordpress_gets_no_stubs() {
        let (theme, home, _) = theme_and_home();
        write(theme.path(), "artisan", "#!/usr/bin/env php");
        write(
            theme.path(),
            "composer.json",
            r#"{"require": {"laravel/framework": "^11.0"}}"#,
        );
        assert_eq!(stubs_for(theme.path(), &[], home.path()), None);
    }

    #[test]
    fn test_a_parent_of_plugins_and_themes_gets_the_stubs() {
        let (_, home, stubs) = theme_and_home();
        let work = plugin_and("theme/style.css", THEME);
        assert_eq!(stubs_for(work.path(), &[], home.path()), Some(stubs));
    }

    #[test]
    fn test_no_stub_folder_means_no_stubs() {
        let (theme, _, _) = theme_and_home();
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(stubs_for(theme.path(), &[], empty.path()), None);
    }

    #[test]
    fn test_a_linked_stub_folder_is_refused() {
        use std::os::unix::fs::symlink;
        let (theme, _, _) = theme_and_home();
        let elsewhere = tempfile::tempdir().unwrap();
        let target = install_stubs(elsewhere.path());

        let leaf = tempfile::tempdir().unwrap();
        fs::create_dir_all(leaf.path().join(INSTALLED).parent().unwrap()).unwrap();
        symlink(&target, leaf.path().join(INSTALLED)).unwrap();
        assert_eq!(stubs_for(theme.path(), &[], leaf.path()), None);

        // A link further up, still inside the tools folder.
        let parent = tempfile::tempdir().unwrap();
        let tools = parent.path().join(".local/share/zenith/tools/php");
        fs::create_dir_all(&tools).unwrap();
        symlink(
            elsewhere
                .path()
                .join(".local/share/zenith/tools/php/wordpress"),
            tools.join("wordpress"),
        )
        .unwrap();
        assert_eq!(stubs_for(theme.path(), &[], parent.path()), None);
    }

    #[test]
    fn test_a_relative_home_is_not_used() {
        let (theme, home, _) = theme_and_home();
        // The same folder, named from the current one.
        let depth = std::env::current_dir().unwrap().components().count();
        let relative =
            PathBuf::from("../".repeat(depth)).join(home.path().strip_prefix("/").unwrap());
        assert!(relative.join(INSTALLED).is_dir(), "the fixture resolves");
        assert_eq!(stubs_for(theme.path(), &[], &relative), None);
    }

    struct Theme {
        home: tempfile::TempDir,
        server: lsp::FakeLanguageServer,
        /// The theme folder, the open buffer and its language server registration.
        _open: Box<dyn std::any::Any>,
    }

    impl Theme {
        fn stubs(&self) -> PathBuf {
            self.home.path().join(INSTALLED)
        }

        /// The stub messages received since the last call.
        fn stub_messages(&mut self) -> Vec<serde_json::Value> {
            std::iter::from_fn(|| {
                self.server
                    .try_receive_notification::<lsp::notification::DidChangeConfiguration>()
                    .now_or_never()
                    .flatten()
            })
            .map(|params| params.settings)
            .filter(|settings| settings.get("stubs").is_some())
            .collect()
        }

        fn message(&self) -> serde_json::Value {
            serde_json::json!({ "stubs": { "path": self.stubs().to_str().unwrap() } })
        }
    }

    /// A window on a theme folder with one PHP file open and the server `name` running for it.
    async fn open_theme<'a>(
        cx: &'a mut TestAppContext,
        name: &'static str,
        installed: bool,
    ) -> (Theme, &'a mut VisualTestContext) {
        crate::TEST_CANDIDATES.with(|slot| *slot.borrow_mut() = Some(Vec::new()));
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            workspace::init(app_state.clone(), cx);
            crate::init(cx);
            app_state
        });
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), "style.css", THEME);
        let home = tempfile::tempdir().unwrap();
        if installed {
            install_stubs(home.path());
        }
        TEST_HOME.with(|slot| *slot.borrow_mut() = Some(home.path().to_path_buf()));
        let root = folder.path().to_str().unwrap().to_string();
        app_state
            .fs
            .as_fake()
            .insert_tree(
                &root,
                serde_json::json!({ "style.css": THEME, "a.php": "<?php\n" }),
            )
            .await;
        let project = Project::test(app_state.fs.clone(), [folder.path()], cx).await;
        let registry = project.read_with(cx, |project, _| project.languages().clone());
        registry.add(Arc::new(Language::new(
            LanguageConfig {
                name: "PHP".into(),
                matcher: LanguageMatcher {
                    path_suffixes: vec!["php".into()],
                    ..Default::default()
                }
                .into(),
                ..Default::default()
            },
            None,
        )));
        let mut servers = registry.register_fake_lsp(
            "PHP",
            FakeLspAdapter {
                name,
                ..Default::default()
            },
        );
        let window_project = project.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            workspace::MultiWorkspace::test_new(window_project, window, cx)
        });
        cx.executor().allow_parking();
        let path = folder.path().join("a.php");
        let buffer = project
            .update(cx, |project, cx| {
                project.open_local_buffer_with_lsp(path, cx)
            })
            .await
            .unwrap();
        let server = servers.next().await.expect("the server starts");
        cx.run_until_parked();
        let theme = Theme {
            home,
            server,
            _open: Box::new((folder, buffer)),
        };
        (theme, cx)
    }

    #[gpui::test]
    async fn test_a_starting_phpantom_is_told_where_the_stubs_are(cx: &mut TestAppContext) {
        let (mut theme, _cx) = open_theme(cx, "phpantom", true).await;
        let expected = theme.message();
        assert_eq!(theme.stub_messages(), [expected]);
    }

    #[gpui::test]
    async fn test_another_server_is_not_told(cx: &mut TestAppContext) {
        let (mut theme, cx) = open_theme(cx, "other-php-server", true).await;
        assert_eq!(theme.stub_messages(), Vec::<serde_json::Value>::new());
        cx.update(|_, cx| cx.set_global(Installing(false)));
        cx.run_until_parked();
        assert_eq!(theme.stub_messages(), Vec::<serde_json::Value>::new());
    }

    #[gpui::test]
    async fn test_the_stubs_are_sent_when_an_install_ends(cx: &mut TestAppContext) {
        let (mut theme, cx) = open_theme(cx, "phpantom", false).await;
        cx.update(|_, cx| cx.set_global(Installing(true)));
        cx.run_until_parked();
        assert_eq!(theme.stub_messages(), Vec::<serde_json::Value>::new());

        install_stubs(theme.home.path());
        cx.update(|_, cx| cx.set_global(Installing(false)));
        cx.run_until_parked();
        let expected = theme.message();
        assert_eq!(theme.stub_messages(), [expected]);
    }
}
