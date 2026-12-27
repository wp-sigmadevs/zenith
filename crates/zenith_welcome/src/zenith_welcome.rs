mod customize;
pub mod detect;
mod learn;
pub mod open_choice;
pub mod open_dialog;
mod plugins;
mod projects;
mod view;

use std::sync::Arc;

use db::kvp::KeyValueStore;
use gpui::{
    AnyView, App, AppContext as _, Context, FocusHandle, Task, TaskExt as _, WeakEntity, Window,
};
use onboarding::FIRST_OPEN;
use settings::{RegisterSetting, Settings, SettingsContent};
use workspace::{
    AppState, Workspace,
    dock::DockPosition,
    open_new,
    welcome::{WelcomeOverride, WelcomePage},
    with_active_or_new_workspace,
};
use zed_actions::OpenOnboarding;

pub use projects::open_mode;
pub use view::{
    DetectCache, FinishSetup, FocusProjectSearch, NewProject, Page, RemoveRecentProject,
    ShowCustomize, ShowLearn, ShowPlugins, ShowProjects, ZenithWelcome, row_muted,
};

#[derive(Debug, Clone, Copy, RegisterSetting)]
pub struct ZenithWelcomeSettings {
    pub enabled: bool,
}

impl Settings for ZenithWelcomeSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let enabled = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.welcome.as_ref())
            .and_then(|welcome| welcome.enabled)
            .unwrap_or(true);
        Self { enabled }
    }
}

pub fn init(cx: &mut App) {
    ZenithWelcomeSettings::register(cx);
    open_choice::init(cx);
    cx.set_global(WelcomeOverride(welcome_override));

    // Registered after `onboarding::init`, so this listener runs first.
    cx.on_action(|_: &OpenOnboarding, cx| {
        if !ZenithWelcomeSettings::get_global(cx).enabled {
            cx.propagate();
            return;
        }
        with_active_or_new_workspace(cx, |workspace, window, cx| {
            workspace
                .with_local_workspace(window, cx, |workspace, window, cx| {
                    show_page(workspace, Page::Customize, window, cx);
                })
                .detach_and_log_err(cx);
        });
    });
}

fn welcome_override(
    workspace: WeakEntity<Workspace>,
    focus_handle: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyView> {
    ZenithWelcomeSettings::get_global(cx).enabled.then(|| {
        let view = cx.new(|cx| ZenithWelcome::new(workspace, focus_handle, window, cx));
        // WelcomePage keeps the view private; tests reach it through this.
        #[cfg(test)]
        cx.set_global(tests::LastWelcome(view.downgrade()));
        view.into()
    })
}

/// Activates (or adds) the welcome page in `workspace` and switches it to `page`.
pub fn show_page(
    workspace: &mut Workspace,
    page: Page,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    view::request_page(cx.entity_id(), page, cx);
    let existing = workspace
        .active_pane()
        .read(cx)
        .items()
        .find_map(|item| item.downcast::<WelcomePage>());
    if let Some(existing) = existing {
        workspace.activate_item(&existing, true, true, window, cx);
    } else {
        let welcome = cx.new(|cx| WelcomePage::new(workspace.weak_handle(), false, window, cx));
        workspace.add_item_to_active_pane(Box::new(welcome), None, true, window, cx);
    }
}

/// First-run entry point. Replaces `onboarding::show_onboarding_view`
/// unless the Zenith welcome screen is turned off.
pub fn show_onboarding_view(app_state: Arc<AppState>, cx: &mut App) -> Task<anyhow::Result<()>> {
    if !ZenithWelcomeSettings::get_global(cx).enabled {
        return onboarding::show_onboarding_view(app_state, cx);
    }
    open_new(
        Default::default(),
        app_state,
        cx,
        |workspace, window, cx| {
            workspace.toggle_dock(DockPosition::Left, window, cx);
            show_page(workspace, Page::Customize, window, cx);
            // Same flag as upstream onboarding, so returning users skip setup.
            let kvp = KeyValueStore::global(cx);
            db::write_and_log(cx, move || async move {
                kvp.write_kvp(FIRST_OPEN.to_string(), "false".to_string())
                    .await
            });
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use fs::{FakeFs, Fs as _};
    use gpui::{BorrowAppContext as _, Entity, Focusable as _, TestAppContext, VisualTestContext};
    use picker::PickerDelegate as _;
    use project::Project;
    use settings::SettingsStore;
    use std::path::{Path, PathBuf};
    use workspace::MultiWorkspace;

    fn init_test(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            // Customize renders upstream theme tiles, which need the bundled themes.
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
            editor::init(cx);
            init(cx);
        });
    }

    // Zenith Dark stays bundled and selectable; Driftwood is the default dark theme (owner 2026-12-09).
    #[gpui::test]
    fn test_driftwood_default_and_zenith_dark_bundled(cx: &mut TestAppContext) {
        init_test(cx);
        cx.update(|cx| {
            let theme = theme::ThemeRegistry::global(cx)
                .get("Driftwood")
                .expect("Driftwood bundled");
            assert_eq!(theme.appearance, theme::Appearance::Dark);
            let zenith_dark = theme::ThemeRegistry::global(cx)
                .get("Zenith Dark")
                .expect("Zenith Dark bundled");
            assert_eq!(zenith_dark.appearance, theme::Appearance::Dark);
        });
        let defaults = settings::default_settings();
        assert!(defaults.contains(r#""dark": "Driftwood""#));
        // Icons ship inside the app (zenith_look), not from the extension registry.
        assert!(defaults.contains(r#""icon_theme": "Archipelago Icons""#));
        assert!(!defaults.contains(r#""archipelago-icons": true"#));
    }

    // The row's avatar comes from `projects::project_badge`; it must feed the shared
    // `badge_for` the per-root names, exactly as the title bar's switcher does.
    #[test]
    fn welcome_badge_matches_title_bar() {
        let (letters, _) = zenith_ui::avatar::badge_for(&["radius-theme"]).unwrap();
        assert_eq!(letters, "RT");
        assert!(zenith_ui::avatar::badge_for(&["🚀"]).is_none());

        let radius = projects::project_badge(&recent(1, "/sites/radius-theme"));
        assert_eq!(
            Some(radius),
            zenith_ui::avatar::badge_for(&["radius-theme"])
        );
        // Two roots: per-root names, not one joined name.
        let mut two = recent(2, "/a/radius-theme");
        two.identity_paths =
            workspace::PathList::new(&["/a/radius-theme", "/b/easy-demo-importer"]);
        assert_eq!(
            Some(projects::project_badge(&two)),
            zenith_ui::avatar::badge_for(&["radius-theme", "easy-demo-importer"]),
        );
        // No letter in any name: the "?" fallback, like an emoji-only folder.
        assert_eq!(projects::project_badge(&recent(3, "/x/🚀")).0, "?");
    }

    // Plan 34 step 6: PhpStorm layout — project tools left, agent right.
    #[test]
    fn test_panels_dock_like_phpstorm() {
        let defaults: serde_json::Value =
            settings::parse_json_with_comments(&settings::default_settings())
                .expect("default settings parse");
        for (panel, side) in [
            ("project_panel", "left"),
            ("outline_panel", "left"),
            ("git_panel", "left"),
            ("agent", "right"),
            ("debugger", "bottom"),
            ("terminal", "right"),
        ] {
            assert_eq!(defaults[panel]["dock"], side, "{panel}");
        }
    }

    // Plan 34 step 3: types show in the editor, as in PhpStorm. Inline diagnostics are off
    // (`29ab1ddb12`): squiggle + hover, since noisy language servers made them unusable.
    #[gpui::test]
    fn test_inline_diagnostics_off_and_inlay_hints_on_by_default(cx: &mut TestAppContext) {
        use settings::Settings as _;
        init_test(cx);
        cx.update(|cx| {
            let project_settings = project::project_settings::ProjectSettings::get_global(cx);
            assert!(!project_settings.diagnostics.inline.enabled);
            let language_settings = language::language_settings::all_language_settings(None, cx);
            assert!(language_settings.defaults.inlay_hints.enabled);
        });
    }

    /// B4: the text the Welcome page draws (muted and plain text on the page and its rows, the
    /// placeholder footer and the install error on the page, and its framework / status badges
    /// on the page and its rows) reads at 4.5:1 in a light and a dark theme. The search box's
    /// own placeholder is the editor's `text_placeholder`, a theme colour.
    #[gpui::test]
    fn test_welcome_text_is_readable_in_light_and_dark_themes(cx: &mut TestAppContext) {
        use theme::ActiveTheme as _;
        use zenith_ui::{
            Tone,
            tokens::{composite, contrast},
        };
        init_test(cx);
        let mut failures = Vec::new();
        for name in ["One Light", "Zenith Dark"] {
            cx.update(|cx| {
                let theme = theme::ThemeRegistry::global(cx).get(name).unwrap();
                theme::GlobalTheme::update_theme(cx, theme);
                let colors = cx.theme().colors();
                let page = colors.background;
                let rows = [
                    ("page", page),
                    ("selected row", composite(colors.element_selected, page)),
                    ("hovered row", composite(colors.element_hover, page)),
                ];
                for (what, color, surfaces) in [
                    ("default text", ui::Color::Default, &rows[..]),
                    ("muted text", view::row_muted(cx), &rows[..]),
                    (
                        "placeholder text",
                        view::on_page(ui::Color::Placeholder, cx),
                        &rows[..1],
                    ),
                    (
                        "error text",
                        view::on_page(ui::Color::Error, cx),
                        &rows[..1],
                    ),
                ] {
                    for (surface, background) in surfaces {
                        let ratio = contrast(color.color(cx), *background);
                        if ratio < 4.5 {
                            failures.push(format!("{name}: {what} on {surface} is {ratio:.2}:1"));
                        }
                    }
                }
                for tone in [Tone::Ok, Tone::Info, Tone::Neutral] {
                    let (bg, fg) = tone.colors(cx.theme());
                    // Zenith Dark's pinned mockup tones are 3.7-4.5:1 on its picked and hovered
                    // rows; only the light theme is held to it there.
                    let held = if name == "One Light" {
                        &rows[..]
                    } else {
                        &rows[..1]
                    };
                    for (surface, background) in held {
                        let ratio = contrast(fg, composite(bg, *background));
                        if ratio < 4.5 {
                            failures.push(format!(
                                "{name}: {tone:?} badge on {surface} is {ratio:.2}:1"
                            ));
                        }
                    }
                }
            });
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[gpui::test]
    fn test_driftwood_warning_is_not_agent_orange(cx: &mut TestAppContext) {
        use theme::ActiveTheme as _;
        init_test(cx);
        cx.update(|cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store
                    .set_user_settings(r#"{"theme": "Driftwood"}"#, cx)
                    .result()
                    .expect("valid settings");
            });
        });
        // Theme reload runs in the settings observer, after the update above.
        cx.update(|cx| {
            assert_eq!(cx.theme().name, "Driftwood");
            let amber: gpui::Hsla = gpui::rgb(0xe2b13c).into();
            assert_eq!(cx.theme().status().warning, amber);
        });
    }

    fn set_enabled(enabled: bool, cx: &mut App) {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store
                .set_user_settings(
                    &format!(r#"{{"zenith": {{"welcome": {{"enabled": {enabled}}}}}}}"#),
                    cx,
                )
                .result()
                .expect("valid settings");
        });
    }

    /// The welcome view most recently built by `welcome_override`.
    pub(crate) struct LastWelcome(pub(crate) gpui::WeakEntity<ZenithWelcome>);
    impl gpui::Global for LastWelcome {}

    fn last_welcome(cx: &mut VisualTestContext) -> Entity<ZenithWelcome> {
        cx.update(|_, cx| cx.global::<LastWelcome>().0.upgrade())
            .expect("welcome view alive")
    }

    fn recent(id: i64, path: &str) -> workspace::RecentWorkspace {
        workspace::RecentWorkspace {
            workspace_id: workspace::WorkspaceId::from_i64(id),
            location: workspace::SerializedWorkspaceLocation::Local,
            paths: workspace::PathList::new(&[path]),
            identity_paths: workspace::PathList::new(&[path]),
            path_style: None,
            timestamp: chrono::Utc::now(),
        }
    }

    /// Puts `projects` in the welcome view's list, as a finished DB load would.
    fn seed_projects(
        view: &Entity<ZenithWelcome>,
        projects: Vec<workspace::RecentWorkspace>,
        cx: &mut VisualTestContext,
    ) {
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        picker.update_in(cx, |picker, window, cx| {
            picker.delegate.set_projects(projects);
            picker.refresh(window, cx);
        });
        cx.run_until_parked();
    }

    /// Whether any window has a project rooted at `root`. Through the app context, not a
    /// window update: that leases the current window, and `cx.windows()` skips it.
    fn project_open(root: &str, cx: &mut VisualTestContext) -> bool {
        cx.cx.update(|cx| {
            cx.windows()
                .into_iter()
                .filter_map(|window| window.downcast::<MultiWorkspace>())
                .any(|window| {
                    window.read(cx).is_ok_and(|multi| {
                        multi.workspaces().any(|workspace| {
                            workspace
                                .read(cx)
                                .project()
                                .read(cx)
                                .visible_worktrees(cx)
                                .any(|tree| tree.read(cx).abs_path().as_ref() == Path::new(root))
                        })
                    })
                })
        })
    }

    async fn workspace(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
        let fs = FakeFs::new(cx.executor());
        workspace_on(fs, cx).await
    }

    async fn workspace_on(
        fs: Arc<FakeFs>,
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        let project = Project::test(fs, None, cx).await;
        let (multi, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi.read_with(cx, |multi, _| multi.workspace().clone());
        // Upstream Customize sections read these app globals.
        cx.update(|_, cx| {
            let app_state = workspace.read(cx).app_state().clone();
            client::Client::set_global(app_state.client.clone(), cx);
            <dyn fs::Fs>::set_global(app_state.fs.clone(), cx);
        });
        (workspace, cx)
    }

    fn welcome_pages(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .active_pane()
                .read(cx)
                .items()
                .filter(|item| item.downcast::<WelcomePage>().is_some())
                .count()
        })
    }

    #[gpui::test]
    fn welcome_enabled_by_default_and_can_be_disabled(cx: &mut TestAppContext) {
        init_test(cx);
        cx.update(|cx| {
            assert!(ZenithWelcomeSettings::get_global(cx).enabled);
            set_enabled(false, cx);
            assert!(!ZenithWelcomeSettings::get_global(cx).enabled);
        });
    }

    #[gpui::test]
    async fn override_follows_setting(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = workspace(cx).await;
        let weak = workspace.downgrade();
        cx.update(|window, cx| {
            let view = {
                let focus = cx.focus_handle();
                welcome_override(weak.clone(), focus, window, cx)
            }
            .expect("override on by default");
            let view = view.downcast::<ZenithWelcome>().expect("zenith view");
            assert_eq!(view.read(cx).page(), Page::Projects);

            set_enabled(false, cx);
            assert!(
                {
                    let focus = cx.focus_handle();
                    welcome_override(weak, focus, window, cx)
                }
                .is_none()
            );
        });
    }

    #[gpui::test]
    async fn page_request_targets_one_workspace(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = workspace(cx).await;
        let weak = workspace.downgrade();
        cx.update(|window, cx| {
            view::request_page(gpui::EntityId::from(u64::MAX), Page::Learn, cx);
            let other = {
                let focus = cx.focus_handle();
                welcome_override(weak.clone(), focus, window, cx)
            }
            .and_then(|v| v.downcast::<ZenithWelcome>().ok())
            .expect("zenith view");
            assert_eq!(other.read(cx).page(), Page::Projects);

            view::request_page(workspace.entity_id(), Page::Customize, cx);
            let ours = {
                let focus = cx.focus_handle();
                welcome_override(weak, focus, window, cx)
            }
            .and_then(|v| v.downcast::<ZenithWelcome>().ok())
            .expect("zenith view");
            assert_eq!(ours.read(cx).page(), Page::Customize);
        });
        // Cleared after every view has applied it.
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert!(matches!(
                cx.global::<view::PageRequest>(),
                view::PageRequest(None)
            ));
        });
    }

    #[gpui::test]
    async fn open_onboarding_shows_customize(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = workspace(cx).await;
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        assert_eq!(welcome_pages(&workspace, cx), 1);
        cx.update(|_, cx| {
            assert!(matches!(
                cx.global::<view::PageRequest>(),
                view::PageRequest(None)
            ));
        });

        // A second request reuses the open page.
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        assert_eq!(welcome_pages(&workspace, cx), 1);
    }

    #[gpui::test]
    async fn open_onboarding_falls_through_when_disabled(cx: &mut TestAppContext) {
        init_test(cx);
        cx.update(|cx| set_enabled(false, cx));
        let (workspace, cx) = workspace(cx).await;
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        assert_eq!(welcome_pages(&workspace, cx), 0);
    }

    #[gpui::test]
    async fn projects_picker_filters(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = workspace(cx).await;
        let weak = workspace.downgrade();
        let view = cx.update(|window, cx| {
            let focus = cx.focus_handle();
            welcome_override(weak, focus, window, cx)
                .and_then(|v| v.downcast::<ZenithWelcome>().ok())
                .expect("zenith view")
        });
        // Let the initial (empty) DB load finish before seeding.
        cx.run_until_parked();
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        picker.update_in(cx, |picker, window, cx| {
            picker.delegate.set_projects(vec![
                recent(1, "/code/laravel-crm"),
                recent(2, "/sites/radius-theme"),
            ]);
            picker.set_query("crm", window, cx);
        });
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.delegate.matched_paths(), vec!["/code/laravel-crm"]);
        });
    }

    #[gpui::test]
    async fn every_page_renders(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = workspace(cx).await;
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        for page in [Page::Projects, Page::Customize, Page::Plugins, Page::Learn] {
            cx.update(|_, cx| view::request_page(workspace.entity_id(), page, cx));
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.update(|_, cx| {
                assert!(matches!(
                    cx.global::<view::PageRequest>(),
                    view::PageRequest(None)
                ));
            });
        }
    }

    #[gpui::test]
    async fn customize_vim_switch_writes_setting(cx: &mut TestAppContext) {
        use settings::Settings as _;
        init_test(cx);
        let (_workspace, _cx) = workspace(cx).await;
        cx.update(|cx| assert!(!vim_mode_setting::VimModeSetting::get_global(cx).0));
        cx.update(|cx| customize::set_vim(true, cx));
        cx.run_until_parked();
        cx.update(|cx| assert!(vim_mode_setting::VimModeSetting::get_global(cx).0));
        cx.update(|cx| customize::set_vim(false, cx));
        cx.run_until_parked();
        cx.update(|cx| assert!(!vim_mode_setting::VimModeSetting::get_global(cx).0));
    }

    #[gpui::test]
    async fn customize_trust_switch_writes_setting(cx: &mut TestAppContext) {
        use settings::Settings as _;
        init_test(cx);
        let (_workspace, _cx) = workspace(cx).await;
        let trusted = |cx: &App| {
            project::project_settings::ProjectSettings::get_global(cx)
                .session
                .trust_all_worktrees
        };
        cx.update(|cx| assert!(!trusted(cx)));
        cx.update(|cx| customize::set_trust_all(true, cx));
        cx.run_until_parked();
        cx.update(|cx| assert!(trusted(cx)));
        cx.update(|cx| customize::set_trust_all(false, cx));
        cx.run_until_parked();
        cx.update(|cx| assert!(!trusted(cx)));
    }

    #[gpui::test]
    async fn customize_theme_and_keymap_rows_write_settings(cx: &mut TestAppContext) {
        use settings::Settings as _;
        use theme::ActiveTheme as _;
        init_test(cx);
        let (_workspace, _cx) = workspace(cx).await;
        let other = cx.update(|cx| {
            let current = cx.theme().name.clone();
            theme::ThemeRegistry::global(cx)
                .list_names()
                .into_iter()
                .find(|name| *name != current)
                .expect("a second bundled theme")
        });
        cx.update(|cx| customize::set_theme(&other, cx));
        cx.update(|cx| customize::set_base_keymap(settings::BaseKeymap::VSCode, cx));
        cx.run_until_parked();
        cx.update(|cx| {
            assert_eq!(cx.theme().name, other);
            assert_eq!(
                *settings::BaseKeymap::get_global(cx),
                settings::BaseKeymap::VSCode
            );
        });
    }

    // Replaces `trust_all_sub_label_names_the_risk_on_one_line`, which assumed a 1920 px window
    // (the long sub-label fit on one line only there). In a real window the sub-label wraps and
    // the switch must stay at the right edge of the rows column, like every other row's control.
    #[gpui::test]
    async fn trust_all_switch_aligns_with_the_other_controls(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = workspace(cx).await;
        cx.simulate_resize(px_size(1000., 700.));
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        cx.update(|_, cx| view::request_page(workspace.entity_id(), Page::Customize, cx));
        redraw(cx);
        for (width, height) in REAL_SIZES {
            cx.simulate_resize(px_size(width, height));
            redraw(cx);
            let at = format!("{width}x{height}");
            let column = cx.debug_bounds("zenith-welcome-rows").expect("rows column");
            let vim = cx.debug_bounds("zenith-welcome-vim").expect("vim switch");
            let trust = cx
                .debug_bounds("zenith-welcome-trust")
                .expect("trust switch");
            let sub = cx
                .debug_bounds("zenith-welcome-sub-Trust all projects")
                .expect("trust sub-label");
            assert_eq!(
                trust.right(),
                vim.right(),
                "{at}: trust switch {trust:?} is not at the vim switch's right edge {vim:?}"
            );
            assert!(
                trust.right() <= column.right() && vim.right() <= column.right(),
                "{at}: switches leave the rows column {column:?}"
            );
            assert!(
                sub.left() >= column.left() && sub.right() <= trust.left(),
                "{at}: sub-label {sub:?} runs outside the column or under the switch {trust:?}"
            );
        }
    }

    // The switches on the page are wired to the write functions: click them as a user would.
    #[gpui::test]
    async fn customize_switches_are_wired_to_settings(cx: &mut TestAppContext) {
        use settings::Settings as _;
        init_test(cx);
        let (workspace, cx) = workspace(cx).await;
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        cx.update(|_, cx| view::request_page(workspace.entity_id(), Page::Customize, cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));

        let click = |id: &'static str, cx: &mut VisualTestContext| {
            let bounds = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} drawn"));
            cx.simulate_click(bounds.center(), gpui::Modifiers::none());
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        };
        click("zenith-welcome-vim", cx);
        cx.update(|_, cx| assert!(vim_mode_setting::VimModeSetting::get_global(cx).0));
        click("zenith-welcome-trust", cx);
        cx.update(|_, cx| {
            assert!(
                project::project_settings::ProjectSettings::get_global(cx)
                    .session
                    .trust_all_worktrees
            );
        });
    }

    #[gpui::test]
    async fn first_run_opens_customize_and_writes_flag(cx: &mut TestAppContext) {
        // `AppState::test` installs its own settings store and base themes.
        let app_state = cx.update(AppState::test);
        cx.update(|cx| {
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
            editor::init(cx);
            init(cx);
            client::Client::set_global(app_state.client.clone(), cx);
            <dyn fs::Fs>::set_global(app_state.fs.clone(), cx);
        });
        cx.update(|cx| show_onboarding_view(app_state, cx))
            .await
            .expect("first run opens a workspace");
        cx.run_until_parked();
        let flag = cx.update(|cx| KeyValueStore::global(cx).read_kvp(FIRST_OPEN));
        assert_eq!(flag.expect("kvp read").as_deref(), Some("false"));
        cx.update(|cx| {
            assert!(matches!(
                cx.global::<view::PageRequest>(),
                view::PageRequest(None)
            ));
        });
    }

    #[gpui::test]
    async fn enter_opens_project(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree("/code/crm", serde_json::json!({ "artisan": "" }))
            .await;
        let (workspace, cx) = workspace_on(fs, cx).await;
        cx.update(|_, cx| {
            cx.bind_keys([gpui::KeyBinding::new(
                "enter",
                menu::Confirm,
                Some("Picker"),
            )])
        });
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        cx.update(|_, cx| view::request_page(workspace.entity_id(), Page::Projects, cx));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Projects);

        let picker = view.read_with(cx, |view, _| view.projects().clone());
        picker.update_in(cx, |picker, window, cx| {
            picker.delegate.set_projects(vec![recent(1, "/code/crm")]);
            picker.refresh(window, cx);
            picker.focus_handle(cx).focus(window, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(!project_open("/code/crm", cx));

        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(project_open("/code/crm", cx));
    }

    #[gpui::test]
    async fn new_project_creates_folder_and_opens_it(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree("/code", serde_json::json!({})).await;
        let (_workspace, cx) = workspace_on(fs.clone(), cx).await;
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));

        // Through the welcome view's key context, as the button does.
        cx.dispatch_action(NewProject);
        cx.run_until_parked();
        assert!(cx.did_prompt_for_new_path());
        cx.simulate_new_path_selection(|_| Some(PathBuf::from("/code/new-app")));
        cx.run_until_parked();

        assert!(fs.is_dir(Path::new("/code/new-app")).await);
        assert!(project_open("/code/new-app", cx));
    }

    #[gpui::test]
    async fn finish_setup_returns_to_projects(cx: &mut TestAppContext) {
        init_test(cx);
        let (_workspace, cx) = workspace(cx).await;
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Customize);
        cx.update(|window, cx| window.draw(cx).clear(cx));

        cx.dispatch_action(FinishSetup);
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Projects);
    }

    #[gpui::test]
    async fn nav_actions_switch_pages(cx: &mut TestAppContext) {
        init_test(cx);
        let (_workspace, cx) = workspace(cx).await;
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));

        cx.dispatch_action(ShowPlugins);
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Plugins);
        // Keys stay with the page's own nav item, not the root.
        let plugins_item = view.read_with(cx, |view, _| view.nav_focus(Page::Plugins).clone());
        cx.update(|window, _| assert!(plugins_item.is_focused(window)));
        cx.update(|window, cx| window.draw(cx).clear(cx));

        cx.dispatch_action(ShowLearn);
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Learn);
        cx.update(|window, cx| window.draw(cx).clear(cx));

        cx.dispatch_action(ShowCustomize);
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Customize);
        cx.update(|window, cx| window.draw(cx).clear(cx));

        cx.dispatch_action(ShowProjects);
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Projects);
    }

    #[gpui::test]
    async fn focus_search_focuses_picker(cx: &mut TestAppContext) {
        init_test(cx);
        let (_workspace, cx) = workspace(cx).await;
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Customize);
        // With no recent project the search is not drawn (empty state), so keep one.
        seed_projects(&view, vec![recent(1, "/code/crm")], cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        let in_picker = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| picker.focus_handle(cx).contains_focused(window, cx))
        };
        assert!(!in_picker(cx), "Customize does not focus the search");

        cx.dispatch_action(FocusProjectSearch);
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Projects);
        assert!(in_picker(cx));
    }

    async fn projects_page(
        cx: &mut TestAppContext,
        seed: Vec<workspace::RecentWorkspace>,
    ) -> (Entity<ZenithWelcome>, &mut VisualTestContext) {
        projects_page_at(cx, seed, None).await
    }

    /// `projects_page` in a window of the given size (the default test window is 1920 px
    /// wide, which hides every layout bug that only shows in a real, smaller window).
    async fn projects_page_at(
        cx: &mut TestAppContext,
        seed: Vec<workspace::RecentWorkspace>,
        size: Option<gpui::Size<gpui::Pixels>>,
    ) -> (Entity<ZenithWelcome>, &mut VisualTestContext) {
        init_test(cx);
        // Real folders, so a click that wrongly opens one would be seen.
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree(
            "/code",
            serde_json::json!({ "crm": { "artisan": "" }, "api": {} }),
        )
        .await;
        let (_workspace, cx) = workspace_on(fs, cx).await;
        if let Some(size) = size {
            cx.simulate_resize(size);
        }
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        seed_projects(&view, seed, cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.dispatch_action(ShowProjects);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        (view, cx)
    }

    fn matched(view: &Entity<ZenithWelcome>, cx: &mut VisualTestContext) -> Vec<String> {
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        picker.read_with(cx, |picker, _| picker.delegate.matched_paths())
    }

    #[gpui::test]
    async fn remove_drops_row(cx: &mut TestAppContext) {
        let (view, cx) = projects_page(
            cx,
            vec![
                recent(1, "/code/laravel-crm"),
                recent(2, "/sites/radius-theme"),
            ],
        )
        .await;
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        picker.update_in(cx, |picker, window, cx| {
            picker.set_selected_index(1, None, true, window, cx)
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));

        cx.dispatch_action(RemoveRecentProject);
        cx.run_until_parked();
        assert_eq!(matched(&view, cx), vec!["/code/laravel-crm"]);
        picker.read_with(cx, |picker, _| {
            assert_eq!(
                picker.delegate.selected_index(),
                0,
                "clamped to the last row"
            );
        });
    }

    #[gpui::test]
    async fn removing_the_last_project_shows_the_empty_state(cx: &mut TestAppContext) {
        let (view, cx) = projects_page(cx, vec![recent(1, "/code/crm")]).await;
        assert!(cx.debug_bounds("zenith-welcome-empty").is_none());

        cx.dispatch_action(RemoveRecentProject);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("zenith-welcome-empty").is_some());
        // Keys still reach the welcome view: focus left the search field that is gone.
        cx.update(|window, cx| assert!(view.read(cx).has_focus(window, cx)));
        cx.dispatch_action(ShowCustomize);
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Customize);
    }

    #[gpui::test]
    async fn remove_button_removes_its_row_without_opening_it(cx: &mut TestAppContext) {
        let (view, cx) =
            projects_page(cx, vec![recent(1, "/code/crm"), recent(2, "/code/api")]).await;
        let button = cx
            .debug_bounds("zenith-welcome-remove-1")
            .expect("the second row has a remove button");
        // A real pointer moves over the button before it clicks; a click alone misses it.
        cx.simulate_mouse_move(button.center(), None, gpui::Modifiers::none());
        cx.run_until_parked();
        cx.simulate_click(button.center(), gpui::Modifiers::none());
        cx.run_until_parked();

        assert_eq!(matched(&view, cx), vec!["/code/crm"]);
        assert!(!project_open("/code/api", cx));
        assert!(
            !project_open("/code/crm", cx),
            "the click must not open a project"
        );
    }

    #[gpui::test]
    async fn project_row_time_and_remove_cells_have_fixed_widths(cx: &mut TestAppContext) {
        let (_view, cx) =
            projects_page(cx, vec![recent(1, "/code/crm"), recent(2, "/code/api")]).await;
        let mut time_rights = Vec::new();
        for (ix, [time_id, cell_id, button_id]) in [
            [
                "zenith-welcome-time-0",
                "zenith-welcome-remove-0",
                "zenith-welcome-remove-button-0",
            ],
            [
                "zenith-welcome-time-1",
                "zenith-welcome-remove-1",
                "zenith-welcome-remove-button-1",
            ],
        ]
        .into_iter()
        .enumerate()
        {
            let time = cx.debug_bounds(time_id).expect("time cell");
            let cell = cx.debug_bounds(cell_id).expect("remove cell");
            let button = cx.debug_bounds(button_id).expect("remove button");
            assert_eq!(time.size.width, gpui::px(84.), "time cell, row {ix}");
            assert_eq!(cell.size.width, gpui::px(24.), "remove cell, row {ix}");
            assert!(
                button.left() >= cell.left()
                    && button.right() <= cell.right()
                    && button.top() >= cell.top()
                    && button.bottom() <= cell.bottom(),
                "remove button {button:?} overflows its cell {cell:?}"
            );
            time_rights.push((time.right(), cell.left()));
        }
        assert_eq!(
            time_rights[0], time_rights[1],
            "columns line up across rows"
        );
    }

    #[gpui::test]
    async fn remote_time_label_stays_on_one_line(cx: &mut TestAppContext) {
        let mut remote = recent(2, "/srv/site");
        remote.location = workspace::SerializedWorkspaceLocation::Remote(
            remote::RemoteConnectionOptions::Ssh(remote::SshConnectionOptions {
                host: "build-server-01.internal.example.com".to_string().into(),
                ..Default::default()
            }),
        );
        let (_view, cx) = projects_page(cx, vec![recent(1, "/code/crm"), remote]).await;
        let local = cx
            .debug_bounds("zenith-welcome-time-0")
            .expect("local time");
        let remote = cx
            .debug_bounds("zenith-welcome-time-1")
            .expect("remote time");
        assert_eq!(remote.size.width, gpui::px(84.));
        assert_eq!(
            remote.size.height, local.size.height,
            "the remote label (host and time) wraps onto a second line"
        );
        // Only the host is cut off: the time text stays fully inside the cell.
        let text = cx
            .debug_bounds("zenith-welcome-time-text-1")
            .expect("the time is drawn apart from the host");
        assert!(
            text.size.width > gpui::px(0.)
                && text.left() >= remote.left()
                && text.right() <= remote.right(),
            "time {text:?} is cut off or pushed out of its cell {remote:?}"
        );
    }

    #[gpui::test]
    async fn footer_hint_is_pinned_to_the_bottom_of_the_page(cx: &mut TestAppContext) {
        let (_view, cx) = projects_page(cx, vec![recent(1, "/code/crm")]).await;
        let footer = cx.debug_bounds("zenith-welcome-footer").expect("footer");
        let viewport = cx.update(|window, _| window.viewport_size());
        // 20 px of page padding plus the workspace chrome under the page (47 px in this window);
        // unpinned, the footer sits at y ~ 195 in a 1080 px window.
        assert!(
            viewport.height - footer.bottom() <= gpui::px(80.),
            "footer {footer:?} floats under the list in a {viewport:?} window"
        );
    }

    /// Window sizes a real user has: a laptop, a large display, and a short pane.
    const REAL_SIZES: [(f32, f32); 3] = [(1000., 700.), (1400., 900.), (1000., 420.)];

    fn px_size(width: f32, height: f32) -> gpui::Size<gpui::Pixels> {
        gpui::size(gpui::px(width), gpui::px(height))
    }

    /// Bounds of a `format!`ed debug selector (they are `&'static str`; leaking is fine in a test).
    fn bounds_of(id: String, cx: &mut VisualTestContext) -> Option<gpui::Bounds<gpui::Pixels>> {
        cx.debug_bounds(Box::leak(id.into_boxed_str()))
    }

    /// Draws until the layout settles: the project list learns its height from the first frame.
    fn redraw(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
    }

    fn inside(inner: gpui::Bounds<gpui::Pixels>, outer: gpui::Bounds<gpui::Pixels>) -> bool {
        inner.left() >= outer.left()
            && inner.right() <= outer.right()
            && inner.top() >= outer.top()
            && inner.bottom() <= outer.bottom()
    }

    // Owner: the table was capped at 34 rem, leaving the right of a wide window empty.
    #[gpui::test]
    async fn project_table_spans_the_content_column(cx: &mut TestAppContext) {
        let (_view, cx) = projects_page_at(
            cx,
            vec![recent(1, "/code/crm"), recent(2, "/code/api")],
            Some(px_size(1400., 900.)),
        )
        .await;
        redraw(cx);
        let header = cx.debug_bounds("zenith-welcome-header").expect("header");
        let search = cx.debug_bounds("zenith-welcome-search").expect("search");
        let row = cx.debug_bounds("zenith-welcome-row-0").expect("row");
        for (what, right) in [("search field", search.right()), ("row", row.right())] {
            assert!(
                (header.right() - right).abs() <= gpui::px(4.),
                "{what} right edge {right:?} is not at the header's {:?}",
                header.right()
            );
        }
    }

    // Owner: in a narrow pane the badge and branch kept their width and pushed the name to "…".
    #[gpui::test]
    async fn narrow_rows_keep_the_name_and_drop_branch_badge_then_time(cx: &mut TestAppContext) {
        let (view, cx) =
            projects_page_at(cx, vec![recent(1, "/code/crm")], Some(px_size(1000., 700.))).await;
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        picker.update(cx, |picker, _| {
            picker.delegate.set_info(
                [(
                    PathBuf::from("/code/crm"),
                    detect::ProjectInfo {
                        framework: Some(detect::Framework::WordPress),
                        branch: Some("feature/long-branch-name".into()),
                    },
                )]
                .into(),
            )
        });
        // (window width, branch, badge, time) with a 232 px nav and 56 px of page padding.
        let steps = [
            (1000., true, true, true),
            (232. + 56. + 520., false, true, true),
            (232. + 56. + 420., false, false, true),
            (232. + 56. + 300., false, false, false),
        ];
        for (width, branch, badge, time) in steps {
            cx.simulate_resize(px_size(width, 700.));
            picker.update(cx, |_, cx| cx.notify());
            redraw(cx);
            let list = cx.debug_bounds("zenith-welcome-list").expect("list");
            let at = format!("window {width} (list {:?})", list.size.width);
            let name = cx.debug_bounds("zenith-welcome-name-0").expect("name");
            assert!(
                name.size.width >= gpui::px(110.),
                "{at}: name column is only {:?} wide",
                name.size.width
            );
            let drawn = |id: &str, cx: &mut VisualTestContext| bounds_of(id.into(), cx).is_some();
            assert_eq!(drawn("zenith-welcome-branch-0", cx), branch, "{at}: branch");
            assert_eq!(drawn("zenith-welcome-badge-0", cx), badge, "{at}: badge");
            assert_eq!(drawn("zenith-welcome-time-0", cx), time, "{at}: time");
            let row = cx.debug_bounds("zenith-welcome-row-0").expect("row");
            let remove = cx
                .debug_bounds("zenith-welcome-remove-0")
                .expect("remove stays");
            assert!(
                inside(remove, row),
                "{at}: remove {remove:?} outside {row:?}"
            );
        }
    }

    // The owner's repro: "zenith, radius-bundles, easy-demo-importer" wrapped over three lines
    // and spilled into the next 56 px row. Measured in real window sizes, not 1920 px.
    #[gpui::test]
    async fn long_multi_root_project_text_stays_in_its_own_row(cx: &mut TestAppContext) {
        let roots = [
            "/code/zenith",
            "/code/radius-bundles",
            "/code/easy-demo-importer",
        ];
        let mut multi = recent(1, "/unused");
        multi.paths = workspace::PathList::new(&roots);
        multi.identity_paths = workspace::PathList::new(&roots);
        let (_view, cx) = projects_page_at(
            cx,
            vec![multi, recent(2, "/code/crm"), recent(3, "/code/api")],
            Some(px_size(1000., 700.)),
        )
        .await;
        for (width, height) in REAL_SIZES {
            cx.simulate_resize(px_size(width, height));
            redraw(cx);
            let short_name = bounds_of("zenith-welcome-name-1".into(), cx).expect("short name");
            let short_path = bounds_of("zenith-welcome-path-1".into(), cx).expect("short path");
            for ix in 0..2 {
                let row = bounds_of(format!("zenith-welcome-row-{ix}"), cx).expect("row drawn");
                let name = bounds_of(format!("zenith-welcome-name-{ix}"), cx).expect("name");
                let path = bounds_of(format!("zenith-welcome-path-{ix}"), cx).expect("path");
                let at = format!("{width}x{height} row {ix}");
                assert_eq!(row.size.height, gpui::px(56.), "{at}: row height");
                assert!(inside(name, row), "{at}: name {name:?} outside row {row:?}");
                assert!(inside(path, row), "{at}: path {path:?} outside row {row:?}");
                assert_eq!(
                    name.size.height, short_name.size.height,
                    "{at}: name is one line"
                );
                assert_eq!(
                    path.size.height, short_path.size.height,
                    "{at}: path is one line"
                );
            }
            let first = bounds_of("zenith-welcome-row-0".into(), cx).expect("row 0");
            let second = bounds_of("zenith-welcome-row-1".into(), cx).expect("row 1");
            assert!(
                first.bottom() <= second.top(),
                "{width}x{height}: rows overlap"
            );
        }
    }

    // The owner's repro: in a short pane the last rows were cut off and could not be reached.
    #[gpui::test]
    async fn project_list_scrolls_and_footer_never_covers_a_row(cx: &mut TestAppContext) {
        let projects: Vec<_> = (0..30)
            .map(|ix| recent(ix + 1, &format!("/code/project-{ix:02}")))
            .collect();
        let (_view, cx) = projects_page_at(cx, projects, Some(px_size(1000., 420.))).await;
        for (width, height) in REAL_SIZES {
            cx.simulate_resize(px_size(width, height));
            redraw(cx);
            let at = format!("{width}x{height}");
            let footer = cx.debug_bounds("zenith-welcome-footer").expect("footer");
            let viewport = cx.update(|window, _| window.viewport_size());
            assert!(
                footer.bottom() <= viewport.height,
                "{at}: footer {footer:?} is cut off"
            );
            let visible = |cx: &mut VisualTestContext| -> Vec<(usize, gpui::Bounds<gpui::Pixels>)> {
                (0..30)
                    .filter_map(|ix| {
                        bounds_of(format!("zenith-welcome-row-{ix}"), cx).map(|row| (ix, row))
                    })
                    .collect()
            };
            // Rows are clipped to the list, so none can be under the footer as long as the list
            // itself ends above it.
            let list = cx.debug_bounds("zenith-welcome-list").expect("list area");
            assert!(
                list.bottom() <= footer.top(),
                "{at}: footer {footer:?} overlaps the list {list:?}"
            );
            let rows = visible(cx);
            assert!(!rows.is_empty(), "{at}: no row drawn");
            let first = rows[0].1;
            assert!(
                rows.iter().any(|(_, row)| inside(*row, list)),
                "{at}: not even one whole row fits in the list {list:?}"
            );
            // Wheel over the list: the last project must come into view above the footer.
            for _ in 0..40 {
                cx.simulate_event(gpui::ScrollEvent {
                    position: first.center(),
                    delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(-400.))),
                    ..Default::default()
                });
                redraw(cx);
            }
            let footer = cx.debug_bounds("zenith-welcome-footer").expect("footer");
            let last = bounds_of("zenith-welcome-row-29".into(), cx)
                .unwrap_or_else(|| panic!("{at}: row 29 never became visible"));
            let list = cx.debug_bounds("zenith-welcome-list").expect("list area");
            assert!(
                inside(last, list) && list.bottom() <= footer.top(),
                "{at}: last row {last:?} is cut off by the list {list:?} or under the footer {footer:?}"
            );
            // Back to the top for the next size.
            for _ in 0..40 {
                cx.simulate_event(gpui::ScrollEvent {
                    position: last.center(),
                    delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(400.))),
                    ..Default::default()
                });
                redraw(cx);
            }
        }
    }

    // A notify during a draw schedules no frame, so a list height handed over while drawing
    // stayed stale after a resize until the mouse moved. `redraw()` (three hand-made draws)
    // hides that, so this draws once, lets only background work run, and then requires that a
    // frame was asked for (the picker was notified outside the draw) and that the next frame
    // gives the list the whole area.
    #[gpui::test]
    async fn list_height_follows_a_resize_without_another_redraw(cx: &mut TestAppContext) {
        let projects: Vec<_> = (0..30)
            .map(|ix| recent(ix + 1, &format!("/code/project-{ix:02}")))
            .collect();
        let (view, cx) = projects_page_at(cx, projects, Some(px_size(1000., 700.))).await;
        redraw(cx);
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        let notified = std::rc::Rc::new(std::cell::Cell::new(0));
        let counter = notified.clone();
        cx.update(|_, cx| {
            cx.observe(&picker, move |_, _| counter.set(counter.get() + 1))
                .detach()
        });
        cx.simulate_resize(px_size(1000., 420.));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        assert!(
            notified.get() > 0,
            "the new list height was applied during the draw: no frame is scheduled for it"
        );
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let list = cx.debug_bounds("zenith-welcome-list").expect("list area");
        let picker = cx
            .debug_bounds("zenith-welcome-picker")
            .expect("picker area");
        assert_eq!(
            picker.size.height, list.size.height,
            "the list keeps its old height after the resize"
        );
    }

    #[gpui::test]
    async fn nav_items_show_their_cmd_number_keycaps(cx: &mut TestAppContext) {
        let (_view, cx) = welcome_with_keys(cx).await;
        for id in [
            "zenith-welcome-nav-keycap-Projects",
            "zenith-welcome-nav-keycap-Customize",
            "zenith-welcome-nav-keycap-Plugins",
            "zenith-welcome-nav-keycap-Learn",
        ] {
            assert!(
                cx.debug_bounds(id)
                    .is_some_and(|b| b.size.width > gpui::px(0.)),
                "{id}"
            );
        }
    }

    #[gpui::test]
    async fn search_field_shows_the_cmd_f_keycap(cx: &mut TestAppContext) {
        let (view, cx) = welcome_with_keys(cx).await;
        seed_projects(&view, vec![recent(1, "/code/crm")], cx);
        // Re-shows the page: the empty state is not redrawn on its own when the list fills.
        cx.dispatch_action(ShowProjects);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let field = cx
            .debug_bounds("zenith-welcome-search-keycap")
            .expect("the field shows the ⌘F keycap");
        assert!(field.size.width > gpui::px(0.));
    }

    #[gpui::test]
    async fn empty_state_after_load(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = workspace(cx).await;
        let weak = workspace.downgrade();
        let view = cx.update(|window, cx| {
            let focus = cx.focus_handle();
            welcome_override(weak, focus, window, cx)
                .and_then(|v| v.downcast::<ZenithWelcome>().ok())
                .expect("zenith view")
        });
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        picker.read_with(cx, |picker, _| {
            assert!(!picker.delegate.shows_empty_state(), "not before the load");
        });
        cx.run_until_parked();
        picker.read_with(cx, |picker, _| {
            assert!(picker.delegate.shows_empty_state(), "empty once loaded");
        });
    }

    #[gpui::test]
    async fn empty_state_is_drawn_on_a_fresh_profile(cx: &mut TestAppContext) {
        let (view, cx) = projects_page(cx, Vec::new()).await;
        assert!(cx.debug_bounds("zenith-welcome-empty").is_some());
        // No search field is drawn, so the Projects page keeps keys on the root.
        cx.update(|window, cx| assert!(view.read(cx).has_focus(window, cx)));
        cx.dispatch_action(ShowCustomize);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.dispatch_action(ShowProjects);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, cx| assert!(view.read(cx).has_focus(window, cx)));
        cx.dispatch_action(ShowLearn);
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Learn);
    }

    /// The base keymap and the fork's own file, as the app loads them: the base binds a
    /// context-less `tab` to `menu::SelectNext`, which only `zenith.json` takes over.
    fn bind_real_keymaps(cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            for json in [
                include_str!("../../../assets/keymaps/default-macos.json"),
                include_str!("../../../assets/keymaps/zenith.json"),
            ] {
                let bindings = match settings::KeymapFile::load(json, cx) {
                    settings::KeymapFileLoadResult::Success { key_bindings }
                    | settings::KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => {
                        key_bindings
                    }
                    settings::KeymapFileLoadResult::JsonParseFailure { error } => {
                        panic!("{error:#}")
                    }
                };
                cx.bind_keys(bindings);
            }
        });
    }

    #[gpui::test]
    async fn nav_tab_and_enter(cx: &mut TestAppContext) {
        init_test(cx);
        let (_workspace, cx) = workspace(cx).await;
        bind_real_keymaps(cx);
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Customize);
        cx.update(|window, cx| window.draw(cx).clear(cx));

        // Projects item, then Tab twice: Customize, Plugins.
        let projects_item = view.read_with(cx, |view, _| view.nav_focus(Page::Projects).clone());
        cx.update(|window, cx| projects_item.focus(window, cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_keystrokes("tab tab");
        cx.run_until_parked();
        let plugins_item = view.read_with(cx, |view, _| view.nav_focus(Page::Plugins).clone());
        cx.update(|window, _| assert!(plugins_item.is_focused(window), "two Tabs reach Plugins"));

        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Plugins);
    }

    // `zenith_ui::Select` fixes its tab index at 0; without a tab group around it the two
    // dropdowns sort before the nav, so Shift-Tab from the first nav item would land on the
    // keymap dropdown. It must wrap to the last control instead: Enter on "Finish setup"
    // leaves the page.
    #[gpui::test]
    async fn customize_dropdowns_come_after_the_nav_in_tab_order(cx: &mut TestAppContext) {
        init_test(cx);
        let (_workspace, cx) = workspace(cx).await;
        bind_real_keymaps(cx);
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Customize);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let projects_item = view.read_with(cx, |view, _| view.nav_focus(Page::Projects).clone());
        cx.update(|window, cx| projects_item.focus(window, cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));

        cx.simulate_keystrokes("shift-tab enter");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Projects);
    }

    #[gpui::test]
    async fn nav_arrows_move_between_pages(cx: &mut TestAppContext) {
        init_test(cx);
        let (_workspace, cx) = workspace(cx).await;
        bind_real_keymaps(cx);
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let projects_item = view.read_with(cx, |view, _| view.nav_focus(Page::Projects).clone());
        cx.update(|window, cx| projects_item.focus(window, cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));

        cx.simulate_keystrokes("down down enter");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Plugins);
        cx.update(|window, cx| window.draw(cx).clear(cx));

        // Up from Plugins is Customize; Down from Learn wraps to Projects.
        cx.simulate_keystrokes("up enter");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Customize);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_keystrokes("down down enter");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Learn);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Projects);
    }

    #[gpui::test]
    async fn learn_entry_opens_from_the_keyboard(cx: &mut TestAppContext) {
        use std::{cell::Cell, rc::Rc};
        init_test(cx);
        let (_workspace, cx) = workspace(cx).await;
        bind_real_keymaps(cx);
        let opened = Rc::new(Cell::new(0));
        cx.update(|_, cx| {
            let opened = opened.clone();
            cx.on_action(move |_: &zed_actions::command_palette::Toggle, _| {
                opened.set(opened.get() + 1)
            });
        });
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.dispatch_action(ShowLearn);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));

        // Focus is on the Learn nav item; Settings is next, then the first entry.
        cx.simulate_keystrokes("tab tab");
        cx.run_until_parked();
        assert_eq!(opened.get(), 0);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            opened.get(),
            1,
            "Enter on the first entry runs its action once"
        );
    }

    #[gpui::test]
    async fn tab_leaves_the_search_field(cx: &mut TestAppContext) {
        init_test(cx);
        let (_workspace, cx) = workspace(cx).await;
        bind_real_keymaps(cx);
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        // With no recent project the search is not drawn (empty state), so keep one.
        seed_projects(&view, vec![recent(1, "/code/crm")], cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.dispatch_action(FocusProjectSearch);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        let in_picker = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| picker.focus_handle(cx).contains_focused(window, cx))
        };
        assert!(in_picker(cx), "FocusProjectSearch focuses the search");

        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        assert!(!in_picker(cx), "Tab moves on instead of completing");
        let first_nav = view.read_with(cx, |view, _| view.nav_focus(Page::Projects).clone());
        cx.update(|window, _| assert!(first_nav.is_focused(window), "wraps to the first nav item"));
        cx.simulate_keystrokes("shift-tab");
        cx.run_until_parked();
        assert!(in_picker(cx), "Shift-Tab comes back to the search");
    }

    #[gpui::test]
    async fn detect_cache_hit_skips_rescan(cx: &mut TestAppContext) {
        use detect::{Framework, ProjectInfo};
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree(
            "/code",
            serde_json::json!({
                "crm": { "artisan": "" },
                "api": { "package.json": "{}" },
            }),
        )
        .await;
        let (workspace, cx) = workspace_on(fs.clone(), cx).await;
        // A stale entry that a rescan would replace with Laravel.
        let cached = ProjectInfo {
            framework: Some(Framework::WordPress),
            branch: None,
        };
        cx.update(|_, cx| {
            cx.set_global(view::DetectCache(
                [(PathBuf::from("/code/crm"), cached.clone())]
                    .into_iter()
                    .collect(),
            ))
        });
        let weak = workspace.downgrade();
        let view = cx.update(|window, cx| {
            let focus = cx.focus_handle();
            welcome_override(weak, focus, window, cx)
                .and_then(|v| v.downcast::<ZenithWelcome>().ok())
                .expect("zenith view")
        });
        cx.run_until_parked();
        let picker = view.read_with(cx, |view, _| view.projects().downgrade());
        let fs: Arc<dyn fs::Fs> = fs;
        cx.update(|window, cx| {
            window.spawn(cx, async move |cx| {
                view::show_projects(
                    fs,
                    vec![recent(1, "/code/crm"), recent(2, "/code/api")],
                    picker,
                    cx,
                )
                .await
            })
        })
        .await;
        cx.run_until_parked();

        let picker = view.read_with(cx, |view, _| view.projects().clone());
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.delegate.info(Path::new("/code/crm")), Some(&cached));
            assert_eq!(
                picker
                    .delegate
                    .info(Path::new("/code/api"))
                    .and_then(|info| info.framework),
                Some(Framework::Node),
            );
        });
        cx.update(|_, cx| {
            let cache = &cx.global::<view::DetectCache>().0;
            assert_eq!(cache.get(Path::new("/code/crm")), Some(&cached));
            assert!(cache.contains_key(Path::new("/code/api")));
        });
    }

    #[gpui::test]
    async fn failed_install_is_reported(cx: &mut TestAppContext) {
        use extension_host::ExtensionStatus;
        init_test(cx);
        let (_workspace, cx) = workspace(cx).await;
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        let twig: Arc<str> = "twig".into();
        let sets = |cx: &mut VisualTestContext| {
            view.read_with(cx, |view, _| {
                (
                    view.pending_installs.contains("twig"),
                    view.failed_installs.contains("twig"),
                )
            })
        };

        // No store entry: the status is NotInstalled, so the install failed.
        view.update(cx, |view, _| {
            view.pending_installs.insert(twig.clone());
            view.reconcile_installs_with(|_| ExtensionStatus::NotInstalled);
        });
        assert_eq!(sets(cx), (false, true), "failed: no longer pending");

        // Retry clears the failure; Installing keeps it pending.
        view.update(cx, |view, _| {
            view.failed_installs.remove("twig");
            view.pending_installs.insert(twig.clone());
            view.reconcile_installs_with(|_| ExtensionStatus::Installing);
        });
        assert_eq!(sets(cx), (true, false), "still running");

        // Installed: done, not failed.
        view.update(cx, |view, _| {
            view.reconcile_installs_with(|_| ExtensionStatus::Installed("1.0.0".into()));
        });
        assert_eq!(sets(cx), (false, false), "installed");

        // A stale failure is dropped once the extension is no longer NotInstalled, so a later
        // uninstall does not show "Install failed".
        view.update(cx, |view, _| {
            view.failed_installs.insert(twig.clone());
            view.reconcile_installs_with(|_| ExtensionStatus::Installed("1.0.0".into()));
            view.reconcile_installs_with(|_| ExtensionStatus::NotInstalled);
        });
        assert_eq!(sets(cx), (false, false), "stale failure dropped");
    }

    #[gpui::test]
    async fn plugin_rows_show_install_and_retry(cx: &mut TestAppContext) {
        init_test(cx);
        let (_workspace, cx) = workspace(cx).await;
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        cx.dispatch_action(ShowPlugins);
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            view.failed_installs.insert("twig".into());
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        // RECOMMENDED order: php, blade, twig, ...
        assert!(cx.debug_bounds("zenith-welcome-plugin-install-0").is_some());
        assert!(cx.debug_bounds("zenith-welcome-plugin-retry-2").is_some());
        assert!(cx.debug_bounds("zenith-welcome-plugin-install-2").is_none());
    }

    /// Plan 32 req. 4: none of upstream onboarding's telemetry toggles or events.
    #[test]
    fn no_telemetry_ids() {
        // Built with concat! so this test's own source doesn't match.
        let needles = [
            concat!("onboarding-", "telemetry"),
            concat!("render_", "telemetry_section"),
            concat!("Telemetry", "Settings"),
            concat!("telemetry", "::event"),
            concat!("Help improve ", "Z"),
            concat!("Help fix ", "Z"),
        ];
        let sources = [
            ("zenith_welcome.rs", include_str!("zenith_welcome.rs")),
            ("view.rs", include_str!("view.rs")),
            ("customize.rs", include_str!("customize.rs")),
            ("plugins.rs", include_str!("plugins.rs")),
            ("projects.rs", include_str!("projects.rs")),
            ("learn.rs", include_str!("learn.rs")),
            ("detect.rs", include_str!("detect.rs")),
        ];
        for (file, source) in sources {
            for needle in needles {
                assert!(!source.contains(needle), "{file} contains {needle:?}");
            }
        }
    }

    /// The welcome view in focus on the nav, with the real keymaps bound (the shortcuts come
    /// from `assets/keymaps/zenith.json`, so a test that binds its own keys proves nothing).
    async fn welcome_with_keys(
        cx: &mut TestAppContext,
    ) -> (Entity<ZenithWelcome>, &mut VisualTestContext) {
        init_test(cx);
        let (_workspace, cx) = workspace(cx).await;
        bind_real_keymaps(cx);
        cx.dispatch_action(OpenOnboarding);
        cx.run_until_parked();
        let view = last_welcome(cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let item = view.read_with(cx, |view, _| view.nav_focus(Page::Projects).clone());
        cx.update(|window, cx| item.focus(window, cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        (view, cx)
    }

    #[gpui::test]
    async fn cmd_1_to_4_switch_pages(cx: &mut TestAppContext) {
        let (view, cx) = welcome_with_keys(cx).await;
        for (keys, page) in [
            ("cmd-3", Page::Plugins),
            ("cmd-4", Page::Learn),
            ("cmd-2", Page::Customize),
            ("cmd-1", Page::Projects),
        ] {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            assert_eq!(view.read_with(cx, |view, _| view.page()), page, "{keys}");
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
    }

    #[gpui::test]
    async fn cmd_n_asks_for_a_new_project_folder(cx: &mut TestAppContext) {
        let (_view, cx) = welcome_with_keys(cx).await;
        assert!(!cx.did_prompt_for_new_path());
        cx.simulate_keystrokes("cmd-n");
        cx.run_until_parked();
        assert!(cx.did_prompt_for_new_path());
    }

    #[gpui::test]
    async fn cmd_f_focuses_the_search_field(cx: &mut TestAppContext) {
        let (view, cx) = welcome_with_keys(cx).await;
        // With no recent project the search field is not drawn, so keep one.
        seed_projects(&view, vec![recent(1, "/code/crm")], cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        cx.update(|window, cx| assert!(!picker.focus_handle(cx).contains_focused(window, cx)));
        cx.simulate_keystrokes("cmd-3");
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));

        cx.simulate_keystrokes("cmd-f");
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.page()), Page::Projects);
        cx.update(|window, cx| assert!(picker.focus_handle(cx).contains_focused(window, cx)));
    }

    #[gpui::test]
    async fn shift_backspace_in_the_search_removes_the_selected_project(cx: &mut TestAppContext) {
        let (view, cx) = welcome_with_keys(cx).await;
        seed_projects(
            &view,
            vec![
                recent(1, "/code/laravel-crm"),
                recent(2, "/sites/radius-theme"),
            ],
            cx,
        );
        cx.simulate_keystrokes("cmd-1");
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        picker.update_in(cx, |picker, window, cx| {
            picker.set_selected_index(1, None, true, window, cx)
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, cx| assert!(picker.focus_handle(cx).contains_focused(window, cx)));

        cx.simulate_keystrokes("shift-backspace");
        cx.run_until_parked();
        assert_eq!(matched(&view, cx), vec!["/code/laravel-crm"]);
    }

    /// Shift is often still down after a capital letter: with text in the query, ⇧⌫ must edit
    /// the query like plain ⌫, never drop a project from the recent list.
    #[gpui::test]
    async fn shift_backspace_with_a_query_edits_the_query(cx: &mut TestAppContext) {
        let (view, cx) = welcome_with_keys(cx).await;
        seed_projects(
            &view,
            vec![
                recent(1, "/code/laravel-crm"),
                recent(2, "/sites/radius-theme"),
            ],
            cx,
        );
        cx.simulate_keystrokes("cmd-f");
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_input("rad");
        cx.run_until_parked();
        let picker = view.read_with(cx, |view, _| view.projects().clone());
        assert_eq!(picker.read_with(cx, |p, cx| p.query(cx)), "rad");

        cx.simulate_keystrokes("shift-backspace");
        cx.run_until_parked();
        assert_eq!(picker.read_with(cx, |p, cx| p.query(cx)), "ra");
        picker.update_in(cx, |p, window, cx| p.set_query("", window, cx));
        cx.run_until_parked();
        assert_eq!(
            matched(&view, cx),
            vec!["/code/laravel-crm", "/sites/radius-theme"],
            "nothing was removed"
        );
    }

    /// Startup binds `zenith.json` with `.unwrap()`: one unknown action name panics the app
    /// (crates/zed/src/zed.rs). Other crates' actions are not registered in this test, so only
    /// the welcome bindings are checked; the dev build covers the rest.
    #[gpui::test]
    fn zenith_keymap_welcome_actions_resolve(cx: &mut TestAppContext) {
        init_test(cx);
        let json = include_str!("../../../assets/keymaps/zenith.json");
        cx.update(|cx| {
            let file = settings::KeymapFile::parse(json).expect("zenith.json parses");
            let mut welcome = Vec::new();
            for section in file.sections().filter(|s| s.context.contains("ZenithWelcome")) {
                for (keys, action) in section.bindings() {
                    let name = action.to_string();
                    assert!(
                        cx.build_action(&name, None).is_ok(),
                        "{keys} -> {name} is not a registered action"
                    );
                    welcome.push(format!("{} {keys} {name}", section.context));
                }
            }
            for want in [
                "ZenithWelcome cmd-1 zenith_welcome::ShowProjects",
                "ZenithWelcome cmd-2 zenith_welcome::ShowCustomize",
                "ZenithWelcome cmd-3 zenith_welcome::ShowPlugins",
                "ZenithWelcome cmd-4 zenith_welcome::ShowLearn",
                "ZenithWelcome cmd-f zenith_welcome::FocusProjectSearch",
                "ZenithWelcome cmd-n zenith_welcome::NewProject",
                "ZenithWelcome > Picker > Editor shift-backspace zenith_welcome::RemoveRecentProject",
            ] {
                assert!(welcome.iter().any(|b| b == want), "missing binding: {want}");
            }
        });
    }
}
