//! Board 14 trust dialog: the render for `SecurityModal`. Every button and key ends in
//! `zenith_trust` (trust) or `zenith_stay` (stay restricted); nothing here trusts a folder itself.

use gpui::{
    AnyElement, Context, FocusHandle, Focusable, FontWeight, KeyContext, Pixels, Role,
    ScrollHandle, SharedString, Window, point, px,
};
use ui::{ScrollAxes, Scrollbars, ToggleState, WithScrollbar as _, prelude::*};
use workspace::security_modal::SecurityModal;
use zenith_ui::{Badge, FocusRingExt as _, InlineMessage, Tone, ZButton, ZCheckbox, tokens as T};

const BULLET_TASKS: &str = "Tasks and debug sessions do not start";
const BULLET_LSP: &str = "Project language servers stay off";
const BULLET_SETTINGS: &str =
    "Project settings, Zed Agent skills and project MCP servers are ignored";
const BULLET_DEV_CONTAINERS: &str = "Dev containers do not start";
const BODY: &str = "Zenith can run code that comes with a project. Only trust it if you know where it came from. In Restricted Mode you can still read and edit files. Formatting can still run a project's own Prettier.";
const KEYS_HINT: &str = "Press Enter to trust, Escape to stay in Restricted Mode.";
/// Rows the folder list shows before it scrolls (96 px, 24 px rows, 4 px gaps).
const VISIBLE_PATH_ROWS: usize = 3;

/// Focus and scroll state of a scrolling area (the folder list, the body), kept across renders
/// (the modal type is upstream's and has no field for it).
struct PathList {
    focus: FocusHandle,
    scroll: ScrollHandle,
}

pub(crate) fn render(
    m: &mut SecurityModal,
    window: &mut Window,
    cx: &mut Context<SecurityModal>,
) -> AnyElement {
    let paths = m.zenith_paths(cx);
    let title: SharedString = if paths.len() == 1 {
        "Trust this project?".into()
    } else {
        format!("Trust these {} projects?", paths.len()).into()
    };
    let focus = m.focus_handle(cx);
    let next = focus.clone();
    let prev = focus.clone();
    let list = window.use_keyed_state("zenith-trust-path-list", cx, |_, cx| PathList {
        focus: cx.focus_handle().tab_index(0).tab_stop(true),
        scroll: ScrollHandle::new(),
    });
    let (list_focus, list_scroll) = {
        let list = list.read(cx);
        (list.focus.clone(), list.scroll.clone())
    };
    let body = window.use_keyed_state("zenith-trust-body", cx, |_, cx| PathList {
        focus: cx.focus_handle().tab_index(0).tab_stop(true),
        scroll: ScrollHandle::new(),
    });
    let (body_focus, body_scroll) = {
        let body = body.read(cx);
        (body.focus.clone(), body.scroll.clone())
    };
    let colors = cx.theme().colors();
    // Before the modal learns its home folder (a remote one resolves late) paths are not yet
    // shortened to `~`, so the local home is checked too; for a remote project that only hides more.
    let home = std::env::home_dir().map(|home| home.to_string_lossy().into_owned());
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
        .aria_description(format!("{BODY} {KEYS_HINT}"))
        // Esc and the toggle shortcut both mean "stay restricted" (fail-closed).
        .on_action({
            let home = home.clone();
            cx.listener(move |m, _: &menu::Confirm, window, cx| {
                trust(m, home.as_deref(), window, cx)
            })
        })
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
                .max_h((window.viewport_size().height - px(32.)).max(px(0.)))
                .bg(colors.background)
                .rounded(T::R_MODAL)
                .border_1()
                .border_color(colors.border_variant)
                .shadow(T::shadow_popup())
                .child(header(&title, &paths, &list_focus, &list_scroll, cx))
                .child(scrolling_body(
                    m.zenith_has_legacy_settings(cx),
                    body_focus,
                    body_scroll,
                    window,
                    cx,
                ))
                .when_some(scope(m, home.as_deref(), cx), |d, (label, named)| {
                    d.child(scope_row(m, label, named, cx))
                })
                .when_some(scope_error, |d, error| {
                    d.child(
                        div()
                            .flex_none()
                            .px(px(24.))
                            .pt(px(6.))
                            .child(InlineMessage::new(Tone::Error, error)),
                    )
                })
                .child(footer(home, cx)),
        )
        .into_any_element()
}

fn header(
    title: &SharedString,
    paths: &[SharedString],
    list_focus: &FocusHandle,
    list_scroll: &ScrollHandle,
    cx: &App,
) -> impl IntoElement {
    let colors = cx.theme().colors();
    let warn = Color::Custom(T::warn_soft(cx));
    let scrollable = paths.len() > VISIBLE_PATH_ROWS;
    let rows = paths.len();
    let (down, up) = (list_scroll.clone(), list_scroll.clone());
    h_flex()
        .flex_none()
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
                // With more folders than fit it is a tab stop and Up/Down scroll one row.
                .child(
                    v_flex()
                        .id("zenith-trust-paths")
                        .role(Role::List)
                        .aria_label("Folders to trust")
                        .items_start()
                        .max_h(px(96.))
                        .overflow_y_scroll()
                        .track_scroll(list_scroll)
                        .gap(px(4.))
                        .when(scrollable, |d| {
                            d.track_focus(list_focus)
                                .focus_ring_inset(cx)
                                .on_action(move |_: &menu::SelectNext, window, _| {
                                    let next = down.bottom_item() + 1;
                                    if next < rows {
                                        down.scroll_to_item(next);
                                        window.refresh();
                                    }
                                })
                                .on_action(move |_: &menu::SelectPrevious, window, _| {
                                    up.scroll_to_item(up.top_item().saturating_sub(1));
                                    window.refresh();
                                })
                        })
                        .children(paths.iter().enumerate().map(|(ix, path)| {
                            h_flex()
                                .id(("zenith-trust-path", ix))
                                .debug_selector(move || format!("zenith-trust-path-{ix}"))
                                .role(Role::ListItem)
                                .aria_label(path.clone())
                                .max_w_full()
                                .min_h(px(24.))
                                .px(px(8.))
                                .py(px(3.))
                                .gap(px(6.))
                                .rounded(T::R_BADGE)
                                .bg(T::bg_field(cx))
                                .child(
                                    Icon::new(IconName::Folder)
                                        .size(IconSize::XSmall)
                                        .color(Color::Muted),
                                )
                                // A long path wraps; it is never cut off.
                                .child(
                                    div()
                                        .min_w_0()
                                        .font_buffer(cx)
                                        .text_size(T::FS_SMALL)
                                        .text_color(colors.text_muted)
                                        .child(path.clone()),
                                )
                        })),
                ),
        )
}

/// The text and bullets: the only part that gives way in a short window. While it overflows it
/// is a tab stop and Up/Down scroll one line.
fn scrolling_body(
    legacy: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let overflows = scroll.max_offset().y > px(0.);
    // Still tracked while focused, so a window made taller does not strand Enter and Escape.
    let reachable = overflows || focus.is_focused(window);
    let line = window.line_height();
    let (measured, down, up) = (scroll.clone(), scroll.clone(), scroll.clone());
    let body = v_flex()
        // The overflow is only known after layout: draw once more when it changes.
        .on_children_prepainted(move |_, window, cx| {
            if (measured.max_offset().y > px(0.)) != overflows {
                window.defer(cx, |window, _| window.refresh());
            }
        })
        .id("zenith-trust-body")
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .when(reachable, |d| {
            d.role(Role::Group)
                .aria_label("About Restricted Mode")
                .track_focus(&focus)
                .focus_ring_inset(cx)
                .on_action(move |_: &menu::SelectNext, window, _| scroll_by(&down, line, window))
                .on_action(move |_: &menu::SelectPrevious, window, _| scroll_by(&up, -line, window))
        })
        .child(
            div()
                .flex_none()
                .px(px(24.))
                .pt(px(10.))
                .pb(px(4.))
                .text_size(T::FS_BASE)
                .text_color(cx.theme().colors().text_muted)
                .child(BODY),
        )
        .child(bullets(legacy, cx));
    // The bar sits on a parent that does not scroll; on `body` it would move with the text.
    v_flex().min_h_0().child(body).custom_scrollbars(
        Scrollbars::always_visible(ScrollAxes::Vertical).tracked_scroll_handle(&scroll),
        window,
        cx,
    )
}

/// Scrolls by `dy` (positive = down), within the limits.
fn scroll_by(scroll: &ScrollHandle, dy: Pixels, window: &mut Window) {
    let offset = scroll.offset();
    let max = scroll.max_offset().y;
    scroll.set_offset(point(offset.x, (offset.y - dy).clamp(-max, px(0.))));
    window.refresh();
}

fn bullets(legacy: bool, cx: &App) -> impl IntoElement {
    let settings_sub: &'static str = if legacy {
        ".zenith/settings.json, .zed/settings.json"
    } else {
        ".zenith/settings.json"
    };
    v_flex()
        .id("zenith-trust-bullets")
        .flex_none()
        .role(Role::List)
        .aria_label("What Restricted Mode turns off")
        .pt(px(8.))
        .px(px(24.))
        .pb(px(6.))
        .gap(px(10.))
        .child(bullet(0, IconName::PlayOutlined, BULLET_TASKS, None, cx))
        .child(bullet(1, IconName::Settings, BULLET_LSP, None, cx))
        .child(bullet(
            2,
            IconName::Lock,
            BULLET_SETTINGS,
            Some(settings_sub),
            cx,
        ))
        .child(bullet(
            3,
            IconName::Box,
            BULLET_DEV_CONTAINERS,
            Some(".devcontainer/, .devcontainer.json"),
            cx,
        ))
}

fn bullet(
    ix: usize,
    icon: IconName,
    title: &'static str,
    sub: Option<&'static str>,
    cx: &App,
) -> impl IntoElement {
    let colors = cx.theme().colors();
    let name: SharedString = match sub {
        Some(sub) => format!("{title}. {sub}").into(),
        None => title.into(),
    };
    h_flex()
        .id(("zenith-trust-bullet", ix))
        .debug_selector(|| format!("zenith-trust-bullet-{title}"))
        .role(Role::ListItem)
        .aria_label(name)
        .items_start()
        .gap(px(10.))
        .child(
            h_flex()
                .flex_none()
                .size(px(22.))
                .justify_center()
                .rounded(T::R_CTL)
                .bg(T::bg_field(cx))
                .child(
                    Icon::new(icon)
                        .size(IconSize::Small)
                        .color(Color::Custom(T::warn_soft(cx))),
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
                .when_some(sub, |d, sub| d.child(bullet_sub(sub, cx))),
        )
}

fn bullet_sub(sub: &'static str, cx: &App) -> Div {
    div()
        .text_size(T::FS_SMALL)
        .text_color(cx.theme().colors().text_muted)
        .child(sub)
}

/// The checkbox row's text and whether it names the folders ticking the box trusts (`true`),
/// or is upstream's generic sentence (`false`, only single files). `None` = no checkbox: nothing
/// to widen, or one of the folders is too broad to offer (see `folder_is_broad`).
fn scope(m: &SecurityModal, home: Option<&str>, cx: &App) -> Option<(SharedString, bool)> {
    let folders = m.zenith_trust_scope_paths(cx);
    if folders.iter().any(|folder| folder_is_broad(folder, home)) {
        return None;
    }
    if m.zenith_is_single() {
        // A project opened at `/` or `C:\` has no parent: `folders` is empty and the label falls
        // back to the project itself, whose scope would be the whole filesystem.
        if folders.is_empty() {
            return None;
        }
        return m
            .zenith_scope_label(cx)
            .filter(|label| !folder_is_broad(label, home))
            .map(|label| (label, true));
    }
    if folders.is_empty() {
        return m.zenith_scope_label(cx).map(|label| (label, false));
    }
    let names: Vec<&str> = folders.iter().map(|folder| folder.as_ref()).collect();
    Some((names.join(", ").into(), true))
}

/// Trust through the dialog. A box that was ticked and is no longer on screen (the folder set
/// changed to a broad one) is unticked first, so Enter never trusts a scope the user cannot see.
fn trust(
    m: &mut SecurityModal,
    home: Option<&str>,
    window: &mut Window,
    cx: &mut Context<SecurityModal>,
) {
    if m.zenith_trust_parents() && scope(m, home, cx).is_none() {
        m.zenith_set_trust_parents(false, window, cx);
    }
    m.zenith_trust(cx);
}

fn scope_row(
    m: &SecurityModal,
    label: SharedString,
    named: bool,
    cx: &mut Context<SecurityModal>,
) -> impl IntoElement {
    let colors = cx.theme().colors();
    let on = m.zenith_trust_parents();
    let single = m.zenith_is_single();
    let name: SharedString = match (named, single) {
        (true, true) => format!("Trust all projects in {label}, parent folder").into(),
        (true, false) => format!("Trust all projects in {label}").into(),
        (false, _) => label.clone(),
    };
    h_flex()
        .id("zenith-trust-scope")
        .flex_none()
        .debug_selector(|| "zenith-trust-scope".into())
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
                .debug_selector(|| "zenith-trust-parents-label".into())
                .flex_1()
                .min_w_0()
                // A long folder moves to its own line and wraps there: it is never cut or covered.
                .flex_wrap()
                .gap(px(6.))
                .cursor_pointer()
                .on_click(cx.listener(move |m, _, window, cx| {
                    let on = m.zenith_trust_parents();
                    m.zenith_set_trust_parents(!on, window, cx)
                }))
                .when(named, |d| {
                    d.child(Label::new("Trust all projects in").size(LabelSize::Custom(T::FS_BASE)))
                        .child(
                            div()
                                .id("zenith-trust-parents-path")
                                .debug_selector(|| "zenith-trust-parents-path".into())
                                .max_w_full()
                                // About four lines, then it scrolls: the buttons stay in view.
                                .max_h(px(72.))
                                .overflow_y_scroll()
                                .font_buffer(cx)
                                .text_size(T::FS_SMALL)
                                .child(label.clone()),
                        )
                })
                .when(!named, |d| {
                    d.child(Label::new(label.clone()).size(LabelSize::Custom(T::FS_BASE)))
                }),
        )
        .when(single, |d| d.child(Badge::new("Parent folder", Tone::Warn)))
}

/// Whether trusting this folder would trust far too much: the home folder (`~`) or any folder
/// above it (`/Users`, `/home`, `C:\Users`: every account's home), the filesystem or a drive root,
/// or a whole volume (`/Volumes/<name>`). The box is not offered then.
fn folder_is_broad(folder: &str, home: Option<&str>) -> bool {
    // `~` shortening and drive roots leave trailing separators ("~/", "C:\").
    let folder = folder.trim_end_matches(['/', '\\']);
    let drive_root = matches!(folder.as_bytes(), [_, b':']);
    let volume = folder
        .strip_prefix("/Volumes/")
        .is_some_and(|name| !name.contains('/'));
    // Shared home roots by name: a remote home is unknown to the modal, `/home` may link to
    // `/var/home`, and a root user's home is `/root`.
    let parts: Vec<&str> = folder
        .split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .collect();
    let home_root = match parts.as_slice() {
        ["Users"] | ["home"] | ["var", "home"] => true,
        [drive, users] => drive.ends_with(':') && users.eq_ignore_ascii_case("Users"),
        _ => false,
    };
    matches!(folder, "" | "~" | "/Volumes")
        || home_root
        || drive_root
        || volume
        || home.is_some_and(|home| is_ancestor_or_same(folder, home))
}

/// Component-wise (either separator, so a Windows path is handled on any host): whether
/// `folder` is `path` or one of its ancestors. `/Users2` is not an ancestor of `/Users/me`.
fn is_ancestor_or_same(folder: &str, path: &str) -> bool {
    fn parts(s: &str) -> Vec<&str> {
        s.split(['/', '\\']).filter(|p| !p.is_empty()).collect()
    }
    let (folder, path) = (parts(folder), parts(path));
    path.starts_with(&folder)
}

fn footer(home: Option<String>, cx: &mut Context<SecurityModal>) -> impl IntoElement {
    h_flex()
        .flex_none()
        .mt(px(8.))
        .pt(px(18.))
        .px(px(24.))
        .pb(px(20.))
        .gap(px(10.))
        .debug_selector(|| "zenith-trust-footer".into())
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
                .icon_path("icons/zenith_shield_check.svg")
                .large()
                .key_hint("↵")
                .tab_index(4)
                .on_click(
                    cx.listener(move |m, _, window, cx| trust(m, home.as_deref(), window, cx)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui::{Entity, KeyBinding, TestAppContext, VisualTestContext, px};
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
                KeyBinding::new(
                    "shift-tab",
                    zenith_ui::FocusPreviousControl,
                    Some("ZenithDialog"),
                ),
                KeyBinding::new("down", menu::SelectNext, None),
                KeyBinding::new("up", menu::SelectPrevious, None),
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
    async fn test_every_restriction_is_listed(cx: &mut TestAppContext) {
        let (_, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        for selector in [
            "zenith-trust-bullet-Tasks and debug sessions do not start",
            "zenith-trust-bullet-Project language servers stay off",
            "zenith-trust-bullet-Project settings, Zed Agent skills and project MCP servers are ignored",
            "zenith-trust-bullet-Dev containers do not start",
        ] {
            assert!(cx.debug_bounds(selector).is_some(), "{selector}");
        }
    }

    #[gpui::test]
    async fn test_bullet_sub_line_is_plain_text_not_mono(cx: &mut TestAppContext) {
        use gpui::Styled as _;
        let (_, _workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        let mut sub = cx.update(|_, cx| super::bullet_sub("sub", cx));
        assert!(
            sub.style().text.font_family.is_none(),
            "board 14 sets the bullet sub-line in the UI font"
        );
    }

    #[test]
    fn test_shield_icon_is_embedded() {
        use gpui::AssetSource as _;
        let svg = assets::Assets
            .load("icons/zenith_shield_check.svg")
            .expect("load")
            .expect("icons/zenith_shield_check.svg is embedded");
        assert!(std::str::from_utf8(&svg).unwrap().contains("M12 3 5 6v6"));
    }

    #[gpui::test]
    async fn test_trust_button_shows_the_shield_icon(cx: &mut TestAppContext) {
        let (_, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let icon = cx
            .debug_bounds("zenith-trust-continue-icon")
            .expect("Trust and Continue has the shield icon");
        assert!(icon.size.width > px(0.), "{icon:?}");
        assert!(
            cx.debug_bounds("zenith-trust-stay-icon").is_none(),
            "Stay has no icon"
        );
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
        assert!(
            !restricted(&project, cx),
            "the parent the label shows (/a/x/y) is trusted"
        );
        add_worktree(&project, path!("/a/x/z"), cx).await;
        assert!(restricted(&project, cx), "/a/x must stay untrusted");
    }

    fn parents_ticked(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
        let m = modal(workspace, cx).expect("modal open");
        m.read_with(cx, |m, _| m.zenith_trust_parents())
    }

    fn has_scope_row(cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds("zenith-trust-scope").is_some()
    }

    #[gpui::test]
    async fn test_space_on_checkbox_toggles(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(!parents_ticked(&workspace, cx));
        cx.simulate_keystrokes("tab space");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_some());
        assert!(parents_ticked(&workspace, cx));
        assert!(restricted(&project, cx));
    }

    #[gpui::test]
    async fn test_enter_on_checkbox_toggles_and_stays_open(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.simulate_keystrokes("tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_some());
        assert!(parents_ticked(&workspace, cx));
        assert!(restricted(&project, cx));
    }

    #[gpui::test]
    async fn test_shift_tab_from_the_root_wraps_to_trust(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.simulate_keystrokes("shift-tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(!restricted(&project, cx));
    }

    #[gpui::test]
    async fn test_shift_tab_steps_back_to_stay(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.simulate_keystrokes("tab tab tab shift-tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(restricted(&project, cx));
    }

    /// Past Trust the next Tab wraps to the first control, the checkbox.
    #[gpui::test]
    async fn test_tab_wraps_from_trust_to_the_checkbox(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        cx.simulate_keystrokes("tab tab tab tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_some());
        assert!(parents_ticked(&workspace, cx));
        assert!(restricted(&project, cx));
    }

    #[gpui::test]
    async fn test_root_parent_has_no_checkbox_and_tab_lands_on_stay(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/x")], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(
            !has_scope_row(cx),
            "the parent of /x is the filesystem root"
        );
        cx.simulate_keystrokes("tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(restricted(&project, cx));
    }

    #[gpui::test]
    async fn test_volume_parent_has_no_checkbox(cx: &mut TestAppContext) {
        let (_, workspace, cx) = open(&[path!("/Volumes/disk/proj")], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(!has_scope_row(cx));
    }

    #[gpui::test]
    async fn test_home_parent_has_no_checkbox(cx: &mut TestAppContext) {
        let home = std::env::home_dir().expect("home dir");
        let project_path = format!("{}/zenith-trust-proj", home.display());
        let (_, workspace, cx) = open(&[project_path.as_str()], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(!has_scope_row(cx));
    }

    #[gpui::test]
    async fn test_ordinary_parent_keeps_the_checkbox(cx: &mut TestAppContext) {
        let (_, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(has_scope_row(cx));
    }

    #[gpui::test]
    async fn test_several_projects_focus_order(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/a"), path!("/dl/b")], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(has_scope_row(cx));
        // Checkbox, Stay: Enter on Stay leaves the folders restricted.
        cx.simulate_keystrokes("tab tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(restricted(&project, cx));
    }

    fn five() -> [&'static str; 5] {
        [
            path!("/dl/p1"),
            path!("/dl/p2"),
            path!("/dl/p3"),
            path!("/dl/p4"),
            path!("/dl/p5"),
        ]
    }

    /// More folders than fit: the list is the first tab stop, before the checkbox.
    #[gpui::test]
    async fn test_long_path_list_is_the_first_tab_stop(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&five(), &[], cx).await;
        open_modal(&workspace, cx);
        cx.simulate_keystrokes("tab tab tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(restricted(&project, cx), "list, checkbox, Stay");
    }

    #[gpui::test]
    async fn test_short_path_list_is_not_a_tab_stop(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(
            &[path!("/dl/p1"), path!("/dl/p2"), path!("/dl/p3")],
            &[],
            cx,
        )
        .await;
        open_modal(&workspace, cx);
        cx.simulate_keystrokes("tab tab tab enter");
        cx.run_until_parked();
        assert!(!restricted(&project, cx), "checkbox, Stay, Trust");
    }

    #[gpui::test]
    async fn test_down_key_scrolls_the_focused_path_list(cx: &mut TestAppContext) {
        let (_, workspace, cx) = open(&five(), &[], cx).await;
        open_modal(&workspace, cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let top = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.debug_bounds("zenith-trust-path-0").expect("row 0").top()
        };
        let before = top(cx);
        cx.simulate_keystrokes("tab down");
        cx.run_until_parked();
        assert!(top(cx) < before, "one row scrolled out of view");
        cx.simulate_keystrokes("up");
        cx.run_until_parked();
        assert_eq!(top(cx), before);
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    #[gpui::test]
    async fn test_a_short_window_keeps_the_dialog_and_buttons_inside(cx: &mut TestAppContext) {
        let (_, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        cx.simulate_resize(gpui::size(px(1000.), px(400.)));
        open_modal(&workspace, cx);
        draw(cx);
        for selector in ["zenith-trust-modal", "zenith-trust-footer"] {
            let bounds = cx.debug_bounds(selector).expect(selector);
            assert!(
                bounds.top() >= px(0.) && bounds.bottom() <= px(400.),
                "{selector}: {bounds:?}"
            );
        }
    }

    /// The overflowing body is the first tab stop, scrolls with Up/Down, and Enter still trusts.
    #[gpui::test]
    async fn test_an_overflowing_body_scrolls_from_the_keyboard(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        cx.simulate_resize(gpui::size(px(1000.), px(400.)));
        open_modal(&workspace, cx);
        draw(cx);
        let top = |cx: &mut VisualTestContext| {
            draw(cx);
            cx.debug_bounds("zenith-trust-bullet-Tasks and debug sessions do not start")
                .expect("bullet")
                .top()
        };
        let before = top(cx);
        cx.simulate_keystrokes("tab down");
        assert!(top(cx) < before, "the body scrolled");
        cx.simulate_keystrokes("up");
        assert_eq!(top(cx), before);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!restricted(&project, cx), "Enter on the body still trusts");
    }

    /// The thumb is the only 6 px wide quad; it is painted only while the body overflows.
    #[gpui::test]
    async fn test_the_scrollbar_thumb_follows_the_scroll(cx: &mut TestAppContext) {
        let (_, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        cx.simulate_resize(gpui::size(px(1000.), px(400.)));
        open_modal(&workspace, cx);
        let thumb = |cx: &mut VisualTestContext| {
            draw(cx);
            cx.update(|window, _| {
                let width = px(6.).scale(window.scale_factor());
                window
                    .painted_quads()
                    .into_iter()
                    .find(|quad| quad.bounds.size.width == width)
                    .map(|quad| quad.bounds.origin.y)
            })
        };
        let before = thumb(cx).expect("thumb");
        cx.simulate_keystrokes("tab down");
        assert!(thumb(cx).expect("thumb") > before, "the thumb moved down");
        cx.simulate_resize(gpui::size(px(1000.), px(1000.)));
        draw(cx);
        assert!(thumb(cx).is_none(), "no thumb when everything fits");
    }

    #[gpui::test]
    async fn test_an_overflowing_body_is_a_tab_stop_before_the_checkbox(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/dl/shop")], &[], cx).await;
        cx.simulate_resize(gpui::size(px(1000.), px(400.)));
        open_modal(&workspace, cx);
        draw(cx);
        cx.simulate_keystrokes("tab tab tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(restricted(&project, cx), "body, checkbox, Stay");
    }

    #[gpui::test]
    async fn test_a_long_path_wraps_instead_of_truncating(cx: &mut TestAppContext) {
        let long = format!("/dl{}", "/a-very-long-folder-name".repeat(12));
        let (_, workspace, cx) = open(&[long.as_str()], &[], cx).await;
        open_modal(&workspace, cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let row = cx.debug_bounds("zenith-trust-path-0").expect("row 0");
        assert!(
            row.size.height > px(24.),
            "wrapped to several lines: {row:?}"
        );
    }

    #[gpui::test]
    async fn test_a_long_parent_folder_wraps_before_its_badge(cx: &mut TestAppContext) {
        let long = format!("/dl{}/shop", "/a-very-long-folder-name".repeat(6));
        let (_, workspace, cx) = open(&[long.as_str()], &[], cx).await;
        open_modal(&workspace, cx);
        draw(cx);
        let label = cx
            .debug_bounds("zenith-trust-parents-label")
            .expect("label");
        let path = cx.debug_bounds("zenith-trust-parents-path").expect("path");
        assert!(path.right() <= label.right(), "{path:?} in {label:?}");
        assert!(path.size.height > px(24.), "wrapped, not cut: {path:?}");

        cx.simulate_resize(gpui::size(px(360.), px(400.)));
        draw(cx);
        let modal = cx.debug_bounds("zenith-trust-modal").expect("modal");
        let footer = cx.debug_bounds("zenith-trust-footer").expect("footer");
        assert!(footer.bottom() <= modal.bottom(), "{footer:?} in {modal:?}");
    }

    #[test]
    fn test_folder_is_broad() {
        let home = Some("/Users/me");
        for broad in [
            "/",
            "~",
            "~/",
            "",
            "/Volumes",
            "/Volumes/disk",
            "C:",
            "C:\\",
            "/Users/me",
        ] {
            assert!(super::folder_is_broad(broad, home), "{broad}");
        }
        for fine in [
            "/dl",
            "~/Sites",
            "/Volumes/disk/sub",
            "C:\\Users\\me",
            "/Users/me/Sites",
        ] {
            assert!(!super::folder_is_broad(fine, home), "{fine}");
        }
    }

    fn scope_text(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Option<(String, bool)> {
        let m = modal(workspace, cx).expect("modal open");
        m.read_with(cx, |m, cx| {
            super::scope(m, None, cx).map(|(label, named)| (label.to_string(), named))
        })
    }

    #[gpui::test]
    async fn test_several_parents_are_all_named_once_in_order(cx: &mut TestAppContext) {
        let (_, workspace, cx) = open(
            &[path!("/sites/b"), path!("/dl/a"), path!("/dl/c")],
            &[],
            cx,
        )
        .await;
        open_modal(&workspace, cx);
        assert_eq!(
            scope_text(&workspace, cx),
            Some((format!("{}, {}", path!("/dl"), path!("/sites")), true))
        );
    }

    #[gpui::test]
    async fn test_the_same_parent_is_named_once(cx: &mut TestAppContext) {
        let (_, workspace, cx) = open(&[path!("/dl/a"), path!("/dl/b")], &[], cx).await;
        open_modal(&workspace, cx);
        assert_eq!(
            scope_text(&workspace, cx),
            Some((path!("/dl").to_string(), true))
        );
    }

    /// A single-file worktree adds no parent folder, so the box names none and trusts none (the
    /// modal only lists files when no folder is restricted).
    #[gpui::test]
    async fn test_a_single_file_worktree_is_not_named(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[], &[path!("/dl2/other")], cx).await;
        project
            .read_with(cx, |project, _| project.fs().clone())
            .as_fake()
            .insert_file(path!("/dl2/only.php"), Vec::new())
            .await;
        add_worktree(&project, path!("/dl2/only.php"), cx).await;
        open_modal(&workspace, cx);
        let m = modal(&workspace, cx).expect("modal open");
        let listed = m.read_with(cx, |m, cx| m.zenith_paths(cx));
        assert_eq!(listed, [path!("/dl2")], "the file's folder is listed");
        assert!(
            m.read_with(cx, |m, cx| m.zenith_trust_scope_paths(cx))
                .is_empty()
        );
        assert_eq!(
            scope_text(&workspace, cx),
            Some(("Trust all single files".to_string(), false))
        );
        m.update_in(cx, |m, window, cx| {
            m.zenith_set_trust_parents(true, window, cx);
            m.zenith_trust(cx);
        });
        cx.run_until_parked();
        add_worktree(&project, path!("/dl2/other"), cx).await;
        assert!(
            restricted(&project, cx),
            "the file's folder was not named, so not trusted"
        );
    }

    /// The label cannot drift from what is trusted: every named folder is trusted, a sibling of
    /// a folder that was not named is not.
    #[gpui::test]
    async fn test_every_named_folder_is_trusted_and_nothing_else(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(
            &[path!("/dl/a"), path!("/sites/b")],
            &[path!("/dl/c"), path!("/sites/d"), path!("/other/e")],
            cx,
        )
        .await;
        open_modal(&workspace, cx);
        let (label, _) = scope_text(&workspace, cx).expect("checkbox");
        assert_eq!(label, format!("{}, {}", path!("/dl"), path!("/sites")));
        let m = modal(&workspace, cx).expect("modal open");
        m.update_in(cx, |m, window, cx| {
            m.zenith_set_trust_parents(true, window, cx);
            m.zenith_trust(cx);
        });
        cx.run_until_parked();
        add_worktree(&project, path!("/dl/c"), cx).await;
        add_worktree(&project, path!("/sites/d"), cx).await;
        assert!(!restricted(&project, cx), "both named folders are trusted");
        add_worktree(&project, path!("/other/e"), cx).await;
        assert!(
            restricted(&project, cx),
            "a folder that was not named is not"
        );
    }

    #[gpui::test]
    async fn test_one_broad_folder_hides_the_checkbox_for_several_projects(
        cx: &mut TestAppContext,
    ) {
        let (_, workspace, cx) = open(&[path!("/dl/a"), path!("/Volumes/disk/p")], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(!has_scope_row(cx));
    }

    #[gpui::test]
    async fn test_the_home_folder_hides_the_checkbox_for_several_projects(cx: &mut TestAppContext) {
        let home = std::env::home_dir().expect("home dir");
        let in_home = format!("{}/zenith-trust-proj", home.display());
        let (_, workspace, cx) = open(&[path!("/dl/a"), in_home.as_str()], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(!has_scope_row(cx));
    }

    /// Trusting `/Users` would trust every account's home, so any ancestor of the home folder
    /// is as broad as the home folder itself.
    #[test]
    fn test_an_ancestor_of_home_is_broad() {
        for (folder, home) in [
            ("/Users", "/Users/me"),
            ("/Users/", "/Users/me"),
            ("/home", "/home/me"),
            ("C:\\Users", "C:\\Users\\me"),
            ("/a/b", "/a/b/c/d"),
        ] {
            assert!(super::folder_is_broad(folder, Some(home)), "{folder}");
        }
        for (folder, home) in [
            ("/Users/me/Sites", "/Users/me"),
            ("/Users2", "/Users/me"),
            ("/Use", "/Users/me"),
            ("/home/other", "/home/me"),
            ("/dl", "/Users/me"),
        ] {
            assert!(!super::folder_is_broad(folder, Some(home)), "{folder}");
        }
    }

    /// The shared home roots are broad by name, whatever home the modal knows: a remote home is
    /// private to the modal, and `/home` may link to `/var/home` or the user may be root.
    #[test]
    fn test_shared_home_roots_are_broad_by_name() {
        for folder in [
            "/Users",
            "/home",
            "/home/",
            "/var/home",
            "C:\\Users",
            "d:\\users\\",
        ] {
            assert!(super::folder_is_broad(folder, None), "{folder}");
            assert!(super::folder_is_broad(folder, Some("/root")), "{folder}");
        }
        for folder in [
            "/home/alice",
            "/Users/alice",
            "/var/homes",
            "/var",
            "/srv/home",
            "C:\\Users\\me",
        ] {
            assert!(!super::folder_is_broad(folder, None), "{folder}");
        }
    }

    #[gpui::test]
    async fn test_a_project_opened_at_the_filesystem_root_has_no_checkbox(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&["/"], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(modal(&workspace, cx).is_some());
        assert!(
            !has_scope_row(cx),
            "ticking it would trust the whole filesystem"
        );
        cx.simulate_keystrokes("tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(restricted(&project, cx), "first Tab lands on Stay");
    }

    /// `/Users/me` as the project: its parent `/Users` holds every account's home.
    #[gpui::test]
    async fn test_the_home_folder_as_a_project_has_no_checkbox(cx: &mut TestAppContext) {
        let home = std::env::home_dir().expect("home dir");
        let (_, workspace, cx) = open(&[home.to_str().unwrap()], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(!has_scope_row(cx));
    }

    #[gpui::test]
    async fn test_a_project_deeper_in_home_keeps_the_checkbox(cx: &mut TestAppContext) {
        let home = std::env::home_dir().expect("home dir");
        let deep = format!("{}/zenith-trust-sites/shop", home.display());
        let (_, workspace, cx) = open(&[deep.as_str()], &[], cx).await;
        open_modal(&workspace, cx);
        assert!(has_scope_row(cx));
    }

    /// A box ticked and then hidden (the modal's set changed to a broad folder) must not widen
    /// what Enter trusts: only the project itself.
    #[gpui::test]
    async fn test_enter_ignores_a_ticked_box_that_is_not_shown(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/x")], &[path!("/y")], cx).await;
        open_modal(&workspace, cx);
        let m = modal(&workspace, cx).expect("modal open");
        m.update_in(cx, |m, window, cx| {
            m.zenith_set_trust_parents(true, window, cx)
        });
        assert!(!has_scope_row(cx));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(!restricted(&project, cx), "the project itself is trusted");
        add_worktree(&project, path!("/y"), cx).await;
        assert!(restricted(&project, cx), "nothing wider than the project");
    }

    #[gpui::test]
    async fn test_trust_button_ignores_a_ticked_box_that_is_not_shown(cx: &mut TestAppContext) {
        let (project, workspace, cx) = open(&[path!("/x")], &[path!("/y")], cx).await;
        open_modal(&workspace, cx);
        let m = modal(&workspace, cx).expect("modal open");
        m.update_in(cx, |m, window, cx| {
            m.zenith_set_trust_parents(true, window, cx)
        });
        assert!(!has_scope_row(cx));
        // No checkbox: Stay, then Trust.
        cx.simulate_keystrokes("tab tab enter");
        cx.run_until_parked();
        assert!(modal(&workspace, cx).is_none());
        assert!(!restricted(&project, cx), "the project itself is trusted");
        add_worktree(&project, path!("/y"), cx).await;
        assert!(restricted(&project, cx), "nothing wider than the project");
    }
}
