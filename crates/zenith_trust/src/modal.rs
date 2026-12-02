//! Board 14 trust dialog: the render for `SecurityModal`. Every button and key ends in
//! `zenith_trust` (trust) or `zenith_stay` (stay restricted); nothing here trusts a folder itself.

use gpui::{
    AnyElement, Context, Focusable, FontWeight, KeyContext, Role, SharedString, Window, px,
};
use ui::{ToggleState, prelude::*};
use workspace::security_modal::SecurityModal;
use zenith_ui::{Badge, InlineMessage, Tone, ZButton, ZCheckbox, tokens as T};

const BULLET_TASKS: &str = "Tasks and debug configurations in .zenith/ do not load";
const BULLET_LSP: &str = "Project language servers stay off";
const BULLET_SETTINGS: &str = "Project settings, agent skills and MCP servers are ignored";
const BODY: &str = "Zenith can run code that comes with a project. Only trust it if you know where it came from. In Restricted Mode you can still read and edit files.";

pub(crate) fn render(
    m: &mut SecurityModal,
    window: &mut Window,
    cx: &mut Context<SecurityModal>,
) -> AnyElement {
    let colors = cx.theme().colors();
    let paths = m.zenith_paths(cx);
    let title: SharedString = if paths.len() == 1 {
        "Trust this project?".into()
    } else {
        format!("Trust these {} projects?", paths.len()).into()
    };
    let focus = m.focus_handle(cx);
    let next = focus.clone();
    let prev = focus.clone();
    let scope_error = m
        .zenith_trust_parents()
        .then(|| m.zenith_scope_error(cx))
        .flatten();

    let mut context = KeyContext::default();
    context.add("SecurityModal");
    context.add(zenith_ui::DIALOG_CONTEXT);

    v_flex()
        .id("zenith-trust-root")
        // The focused root carries both contexts: Tab is bound in `ZenithDialog`, and the
        // inner container would be below the focused node.
        .key_context(context)
        .track_focus(&focus)
        .tab_group()
        .on_action(move |_: &zenith_ui::FocusNextControl, window, cx| {
            zenith_ui::move_focus(&next, true, window, cx)
        })
        .on_action(move |_: &zenith_ui::FocusPreviousControl, window, cx| {
            zenith_ui::move_focus(&prev, false, window, cx)
        })
        .role(Role::AlertDialog)
        .aria_label(title.clone())
        // Esc and the toggle shortcut both mean "stay restricted" (fail-closed).
        .on_action(cx.listener(|m, _: &menu::Confirm, _, cx| m.zenith_trust(cx)))
        .on_action(cx.listener(|m, _: &menu::Cancel, _, cx| m.zenith_stay(cx)))
        .on_action(cx.listener(|m, _: &workspace::ToggleWorktreeSecurity, _, cx| m.zenith_stay(cx)))
        .child(
            v_flex()
                .id("zenith-trust-modal")
                .debug_selector(|| "zenith-trust-modal".into())
                .w(zenith_ui::surface::dialog_width(
                    window.viewport_size().width,
                    window.rem_size(),
                ))
                .bg(colors.background)
                .rounded(T::R_MODAL)
                .border_1()
                .border_color(colors.border_variant)
                .shadow(T::shadow_dialog())
                .child(header(&title, &paths, cx))
                .child(
                    div()
                        .px(px(24.))
                        .pt(px(10.))
                        .pb(px(4.))
                        .text_size(T::FS_BASE)
                        .text_color(colors.text_muted)
                        .child(BODY),
                )
                .child(bullets(m.zenith_has_legacy_settings(cx), cx))
                .when_some(m.zenith_scope_label(cx), |d, label| {
                    d.child(scope_row(m, label, cx))
                })
                .when_some(scope_error, |d, error| {
                    d.child(
                        div()
                            .px(px(24.))
                            .pt(px(6.))
                            .child(InlineMessage::new(Tone::Error, error)),
                    )
                })
                .child(footer(cx)),
        )
        .into_any_element()
}

fn header(title: &SharedString, paths: &[SharedString], cx: &App) -> impl IntoElement {
    let colors = cx.theme().colors();
    let warn = Color::Custom(T::rgb(T::WARN_SOFT_2));
    h_flex()
        .items_start()
        .gap(px(14.))
        .pt(px(22.))
        .px(px(24.))
        .pb(px(6.))
        .child(
            h_flex()
                .flex_none()
                .size(px(40.))
                .justify_center()
                .rounded(T::R_ISLAND)
                .bg(cx.theme().status().warning_background)
                .child(Icon::new(IconName::Lock).color(warn)),
        )
        .child(
            v_flex()
                .min_w_0()
                .gap(px(6.))
                .child(
                    Label::new(title.clone())
                        .size(LabelSize::Custom(T::FS_TITLE))
                        .weight(FontWeight::SEMIBOLD),
                )
                // Enter trusts every listed folder, so the list scrolls instead of truncating.
                .child(
                    v_flex()
                        .id("zenith-trust-paths")
                        .max_h(px(96.))
                        .overflow_y_scroll()
                        .gap(px(4.))
                        .children(paths.iter().map(|path| {
                            h_flex()
                                .h(px(24.))
                                .px(px(8.))
                                .gap(px(6.))
                                .rounded(T::R_BADGE)
                                .bg(T::rgb(T::BG_FIELD))
                                .child(
                                    Icon::new(IconName::Folder)
                                        .size(IconSize::XSmall)
                                        .color(Color::Muted),
                                )
                                .child(
                                    div()
                                        .font_buffer(cx)
                                        .text_size(T::FS_SMALL)
                                        .text_color(colors.text_muted)
                                        .child(path.clone()),
                                )
                        })),
                ),
        )
}

fn bullets(legacy: bool, cx: &App) -> impl IntoElement {
    let settings_sub: &'static str = if legacy {
        ".zenith/settings.json, .zed/settings.json"
    } else {
        ".zenith/settings.json"
    };
    v_flex()
        .pt(px(8.))
        .px(px(24.))
        .pb(px(6.))
        .gap(px(10.))
        .child(bullet(IconName::PlayOutlined, BULLET_TASKS, None, cx))
        .child(bullet(IconName::Settings, BULLET_LSP, None, cx))
        .child(bullet(
            IconName::Lock,
            BULLET_SETTINGS,
            Some(settings_sub),
            cx,
        ))
}

fn bullet(
    icon: IconName,
    title: &'static str,
    sub: Option<&'static str>,
    cx: &App,
) -> impl IntoElement {
    let colors = cx.theme().colors();
    h_flex()
        .items_start()
        .gap(px(10.))
        .child(
            h_flex()
                .flex_none()
                .size(px(22.))
                .justify_center()
                .rounded(T::R_CTL)
                .bg(T::rgb(T::BG_FIELD))
                .child(
                    Icon::new(icon)
                        .size(IconSize::Small)
                        .color(Color::Custom(T::rgb(T::WARN_SOFT_2))),
                ),
        )
        .child(
            v_flex()
                .child(
                    div()
                        .text_size(T::FS_BASE)
                        .text_color(colors.text)
                        .child(title),
                )
                .when_some(sub, |d, sub| {
                    d.child(
                        div()
                            .font_buffer(cx)
                            .text_size(T::FS_SMALL)
                            .text_color(colors.text_muted)
                            .child(sub),
                    )
                }),
        )
}

fn scope_row(
    m: &SecurityModal,
    label: SharedString,
    cx: &mut Context<SecurityModal>,
) -> impl IntoElement {
    let colors = cx.theme().colors();
    let on = m.zenith_trust_parents();
    let single = m.zenith_is_single();
    let name: SharedString = if single {
        format!("Trust all projects in {label}").into()
    } else {
        label.clone()
    };
    h_flex()
        .mt(px(12.))
        .mx(px(24.))
        .py(px(10.))
        .px(px(12.))
        .gap(px(10.))
        .rounded(T::R_CARD)
        .bg(colors.border)
        .child(
            ZCheckbox::new("zenith-trust-parents", ToggleState::from(on))
                .aria_label(name)
                .tab_index(1)
                .on_click(cx.listener(|m, state: &ToggleState, window, cx| {
                    m.zenith_set_trust_parents(state.selected(), window, cx)
                })),
        )
        // The text toggles the box like a label does; the box carries the accessible name.
        .child(
            h_flex()
                .id("zenith-trust-parents-label")
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .cursor_pointer()
                .on_click(cx.listener(move |m, _, window, cx| {
                    let on = m.zenith_trust_parents();
                    m.zenith_set_trust_parents(!on, window, cx)
                }))
                .when(single, |d| {
                    d.child(Label::new("Trust all projects in").size(LabelSize::Custom(T::FS_BASE)))
                        .child(
                            div()
                                .font_buffer(cx)
                                .text_size(T::FS_SMALL)
                                .child(label.clone()),
                        )
                })
                .when(!single, |d| {
                    d.child(Label::new(label.clone()).size(LabelSize::Custom(T::FS_BASE)))
                }),
        )
        .when(single, |d| d.child(Badge::new("Parent folder", Tone::Warn)))
}

fn footer(cx: &mut Context<SecurityModal>) -> impl IntoElement {
    h_flex()
        .mt(px(8.))
        .pt(px(18.))
        .px(px(24.))
        .pb(px(20.))
        .gap(px(10.))
        .child(div().flex_1())
        .child(
            ZButton::secondary("zenith-trust-stay", "Stay in Restricted Mode")
                .large()
                .key_hint("⌃⌘S")
                .tab_index(3)
                .on_click(cx.listener(|m, _, _, cx| m.zenith_stay(cx))),
        )
        .child(
            ZButton::primary("zenith-trust-continue", "Trust and Continue")
                .large()
                .key_hint("↵")
                .tab_index(4)
                .on_click(cx.listener(|m, _, _, cx| m.zenith_trust(cx))),
        )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::{Entity, KeyBinding, TestAppContext, VisualTestContext};
    use project::{
        Project,
        trusted_worktrees::{PathTrust, TrustedWorktrees},
    };
    use serde_json::json;
    use util::path;
    use workspace::{MultiWorkspace, Workspace, security_modal::SecurityModal};

    async fn open<'a>(
        roots: &[&str],
        extra_dirs: &[&str],
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Project>,
        Entity<Workspace>,
        &'a mut VisualTestContext,
    ) {
        let app_state = cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            workspace::init(app_state.clone(), cx);
            zenith_ui::init(cx);
            crate::init(cx);
            project::trusted_worktrees::init(Default::default(), cx);
            cx.bind_keys([
                KeyBinding::new("enter", menu::Confirm, None),
                KeyBinding::new("escape", menu::Cancel, None),
                KeyBinding::new("tab", zenith_ui::FocusNextControl, Some("ZenithDialog")),
            ]);
            app_state
        });
        for dir in roots.iter().chain(extra_dirs) {
            app_state
                .fs
                .as_fake()
                .insert_tree(dir, json!({ "a.php": "" }))
                .await;
        }
        let project = Project::test_with_worktree_trust(
            app_state.fs.clone(),
            roots.iter().map(Path::new),
            cx,
        )
        .await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
        (project, workspace, cx)
    }

    fn open_modal(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.show_worktree_trust_security_modal(true, window, cx)
        });
        cx.run_until_parked();
    }

    fn modal(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Option<Entity<SecurityModal>> {
        workspace.read_with(cx, |workspace, cx| {
            workspace.active_modal::<SecurityModal>(cx)
        })
    }

    fn restricted(project: &Entity<Project>, cx: &mut VisualTestContext) -> bool {
        cx.update(|_, cx| {
            TrustedWorktrees::has_restricted_worktrees(&project.read(cx).worktree_store(), cx)
        })
    }

    async fn add_worktree(project: &Entity<Project>, path: &str, cx: &mut VisualTestContext) {
        project
            .update(cx, |project, cx| {
                project.find_or_create_worktree(path, true, cx)
            })
            .await
            .unwrap();
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn test_zenith_renderer_draws_modal(cx: &mut TestAppContext) {
        let (_, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("zenith-trust-modal").is_some());
        let m = modal(&workspace, cx).expect("modal open");
        let paths = m.read_with(cx, |m, cx| m.zenith_paths(cx));
        assert_eq!(paths, [path!("/dl/shop")]);
    }

    #[gpui::test]
    async fn test_enter_trusts(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(restricted(&project, cx));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(!restricted(&project, cx));
    }

    #[gpui::test]
    async fn test_escape_stays_restricted(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(restricted(&project, cx));
    }

    #[gpui::test]
    async fn test_toggle_action_stays_restricted(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.dispatch_action(workspace::ToggleWorktreeSecurity);
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(restricted(&project, cx));
    }

    /// Checkbox, Stay, Trust: the second Tab lands on Stay, so Enter there stays restricted.
    #[gpui::test]
    async fn test_tab_reaches_stay_before_trust(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.simulate_keystrokes("tab tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(restricted(&project, cx));
    }

    #[gpui::test]
    async fn test_tab_reaches_trust_last(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.simulate_keystrokes("tab tab tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(!restricted(&project, cx));
    }

    /// Esc is "stay" wherever focus is, including on the Trust button.
    #[gpui::test]
    async fn test_escape_on_trust_button_stays_restricted(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.simulate_keystrokes("tab tab tab escape");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(restricted(&project, cx));
    }

    #[gpui::test]
    async fn test_parent_checkbox_trusts_parent(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(
            &[path!("/dl/shop")],
            &[path!("/dl/other"), path!("/elsewhere/o")],
            cx,
        )
        .await;
        open_modal(&workspace, cx);
        let m = modal(&workspace, cx).expect("modal open");
        m.update_in(cx, |m, window, cx| {
            m.zenith_set_trust_parents(true, window, cx);
            m.zenith_trust(cx);
        });
        cx.run_until_parked();
        add_worktree(&project, path!("/dl/other"), cx).await;
        assert!(
            !restricted(&project, cx),
            "a sibling under the parent is trusted"
        );
        add_worktree(&project, path!("/elsewhere/o"), cx).await;
        assert!(
            restricted(&project, cx),
            "a folder outside the parent is not"
        );
    }

    /// MUST 1: the hidden scope input is filled only in `SecurityModal::new`, so after the
    /// restricted set changes, ticking the box must refill it from the CURRENT project.
    #[gpui::test]
    async fn test_parent_checkbox_refills_after_path_change(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(
            &[path!("/a/x/p")],
            &[path!("/a/x/y/q"), path!("/a/x/y/r"), path!("/a/x/z")],
            cx,
        )
        .await;
        open_modal(&workspace, cx);
        let m = modal(&workspace, cx).expect("modal open");
        // {p} -> {p, q} -> {q}: the modal was filled for p (scope /a/x), now it shows q.
        add_worktree(&project, path!("/a/x/y/q"), cx).await;
        m.update(cx, |m, cx| m.refresh_restricted_paths(cx));
        cx.update(|_, cx| {
            let store = TrustedWorktrees::try_get_global(cx).expect("store");
            let worktree_store = project.read(cx).worktree_store();
            let p_id = project.read(cx).worktrees(cx).next().unwrap().read(cx).id();
            store.update(cx, |store, cx| {
                store.trust(
                    &worktree_store,
                    [PathTrust::Worktree(p_id)].into_iter().collect(),
                    cx,
                )
            });
        });
        m.update(cx, |m, cx| m.refresh_restricted_paths(cx));
        assert!(m.read_with(cx, |m, _| m.zenith_is_single()));
        assert!(modal(&workspace, cx).is_some());
        let label = m.read_with(cx, |m, cx| m.zenith_scope_label(cx));
        assert_eq!(label.as_deref(), Some(path!("/a/x/y")));

        m.update_in(cx, |m, window, cx| {
            m.zenith_set_trust_parents(true, window, cx);
            m.zenith_trust(cx);
        });
        cx.run_until_parked();
        add_worktree(&project, path!("/a/x/y/r"), cx).await;
        assert!(!restricted(&project, cx), "the parent the label shows (/a/x/y) is trusted");
        add_worktree(&project, path!("/a/x/z"), cx).await;
        assert!(restricted(&project, cx), "/a/x must stay untrusted");
    }
}
