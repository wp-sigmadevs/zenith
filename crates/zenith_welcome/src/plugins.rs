//! Plugins page: the extensions zed-kit installs for PHP/web work, with their
//! install state read from the extension store.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use extension_host::{ExtensionStatus, ExtensionStore};
use gpui::{Action as _, AnyElement, App, ClickEvent, FontWeight, IntoElement, Role, TaskExt as _};
use ui::prelude::*;
use zed_actions::Extensions;
use zenith_ui::{Badge, FocusRingExt as _, Progress, Tone, ZButton, tokens};

use crate::view::ZenithWelcome;

/// Mirrors `auto_install_extensions` in zed-kit's `settings.global.jsonc`.
pub const RECOMMENDED: &[(&str, &str, &str)] = &[
    ("php", "PHP", "Language server, syntax and snippets"),
    ("blade", "Blade", "Laravel Blade templates"),
    ("twig", "Twig", "Twig templates"),
    ("scss", "SCSS", "Sass stylesheets"),
    ("dockerfile", "Dockerfile", "Docker build files"),
    ("make", "Make", "Makefiles"),
    ("http", "HTTP", "Send requests from .http files"),
];

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PluginAction {
    Install,
    /// The last install attempt ended without the extension; offer Retry.
    Failed,
    Busy(&'static str),
    Installed,
    /// Newer version on the extension server.
    Update(Arc<str>),
}

/// `update` is the newest version the server offers, if any.
pub(crate) fn plugin_action(
    status: &ExtensionStatus,
    update: Option<&Arc<str>>,
    failed: bool,
) -> PluginAction {
    match status {
        ExtensionStatus::NotInstalled if failed => PluginAction::Failed,
        ExtensionStatus::NotInstalled => PluginAction::Install,
        ExtensionStatus::Installing => PluginAction::Busy("Installing…"),
        ExtensionStatus::Upgrading => PluginAction::Busy("Updating…"),
        ExtensionStatus::Removing => PluginAction::Busy("Removing…"),
        ExtensionStatus::Installed(installed) => match update {
            Some(version) if version != installed => PluginAction::Update(version.clone()),
            _ => PluginAction::Installed,
        },
    }
}

/// `updates`: extension id → newer version, from `fetch_extensions_with_update_available`.
/// `failed`: installs that ended without the extension (the row shows Retry).
pub fn render_plugins(
    updates: &HashMap<Arc<str>, Arc<str>>,
    failed: &HashSet<Arc<str>>,
    cx: &mut Context<ZenithWelcome>,
) -> impl IntoElement {
    let store = ExtensionStore::try_global(cx);
    let border = cx.theme().colors().border;
    v_flex()
        .max_w(px(560.))
        .child(
            Label::new("Plugins")
                .size(LabelSize::Custom(tokens::FS_DISPLAY))
                .weight(FontWeight::SEMIBOLD),
        )
        .child(div().h(px(14.)))
        .children(
            RECOMMENDED
                .iter()
                .enumerate()
                .map(|(ix, (id, name, description))| {
                    let status = store
                        .as_ref()
                        .map(|store| store.read(cx).extension_status(id))
                        .unwrap_or(ExtensionStatus::NotInstalled);
                    let action = plugin_action(&status, updates.get(*id), failed.contains(*id));
                    let failed_row = action == PluginAction::Failed;
                    let busy_label = match &action {
                        PluginAction::Busy(label) => Some(*label),
                        _ => None,
                    };
                    let (kind, control) = render_control(ix, id, name, action, cx);
                    // Keyboard route to the Extensions page; `ListItem` is not a tab stop. The
                    // row takes tab index 6 + 2 * ix, its button the next one.
                    let open = move |window: &mut Window, cx: &mut App| {
                        let action = Extensions {
                            id: Some(id.to_string()),
                            ..Default::default()
                        };
                        window.dispatch_action(action.boxed_clone(), cx);
                    };
                    div()
                        .id(("plugin-row", ix))
                        .tab_index(6 + 2 * ix as isize)
                        .role(Role::Link)
                        .aria_label(*name)
                        .aria_description(*description)
                        .focus_ring(tokens::R_CTL, cx)
                        .cursor_pointer()
                        .on_action(move |_: &menu::Confirm, window, cx| open(window, cx))
                        .on_click(move |_, window, cx| open(window, cx))
                        .child(
                            h_flex()
                                .gap(px(12.))
                                .py(px(10.))
                                .border_b_1()
                                .border_color(border)
                                .child(
                                    div()
                                        .flex_none()
                                        .size(px(32.))
                                        .rounded(tokens::R_RAIL)
                                        .bg(tokens::bg_field(cx))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(Icon::new(IconName::Blocks).color(Color::Muted)),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .child(
                                            Label::new(*name)
                                                .size(LabelSize::Custom(tokens::FS_BASE))
                                                .weight(FontWeight::SEMIBOLD),
                                        )
                                        .child(if failed_row {
                                            Label::new("Install failed")
                                                .size(LabelSize::Custom(tokens::FS_SMALL))
                                                .color(crate::view::on_page(Color::Error, cx))
                                        } else {
                                            Label::new(busy_label.unwrap_or(*description))
                                                .size(LabelSize::Custom(tokens::FS_SMALL))
                                                .color(Color::Muted)
                                        }),
                                )
                                .child(
                                    div()
                                        .debug_selector(move || {
                                            format!("zenith-welcome-plugin-{kind}-{ix}")
                                        })
                                        .child(control),
                                ),
                        )
                }),
        )
        .child(
            h_flex().pt(px(14.)).child(
                ZButton::secondary("browse-extensions", "Browse All Extensions")
                    .tab_index(6 + 2 * RECOMMENDED.len() as isize)
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Extensions::default().boxed_clone(), cx)
                    }),
            ),
        )
}

/// The row's right-hand control and a short name for it (used by test selectors).
fn render_control(
    ix: usize,
    id: &'static str,
    name: &'static str,
    action: PluginAction,
    cx: &mut Context<ZenithWelcome>,
) -> (&'static str, AnyElement) {
    let element_id = ("plugin-action", ix);
    let tab_index = 7 + 2 * ix as isize;
    // The row itself opens the Extensions page; a button click must not also do that.
    let install = cx.listener(move |this, _: &ClickEvent, _, cx| {
        cx.stop_propagation();
        this.install(Arc::from(id), cx);
    });
    match action {
        PluginAction::Installed => (
            "installed",
            Badge::new("Installed", Tone::Ok).into_any_element(),
        ),
        PluginAction::Busy(label) => (
            "progress",
            div()
                .w(px(96.))
                .child(Progress::indeterminate(("plugin-progress", ix), label))
                .into_any_element(),
        ),
        PluginAction::Install => (
            "install",
            ZButton::secondary(element_id, "Install")
                .icon(IconName::Download)
                .aria_label(format!("Install {name}"))
                .tab_index(tab_index)
                .on_click(install)
                .into_any_element(),
        ),
        PluginAction::Failed => (
            "retry",
            ZButton::secondary(element_id, "Retry")
                .icon(IconName::RotateCw)
                .aria_label(format!("Retry installing {name}"))
                .tab_index(tab_index)
                .on_click(install)
                .into_any_element(),
        ),
        // Same store call as extensions_ui's extension card.
        PluginAction::Update(version) => (
            "update",
            ZButton::secondary(element_id, "Update")
                .aria_label(format!("Update {name} to {version}"))
                .tab_index(tab_index)
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    if let Some(store) = ExtensionStore::try_global(cx) {
                        store.update(cx, |store, cx| {
                            store
                                .upgrade_extension(Arc::from(id), version.clone(), cx)
                                .detach_and_log_err(cx)
                        });
                    }
                })
                .into_any_element(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_action_follows_store_status() {
        let v1: Arc<str> = "1.0.0".into();
        let v2: Arc<str> = "1.1.0".into();
        assert_eq!(
            plugin_action(&ExtensionStatus::NotInstalled, None, false),
            PluginAction::Install
        );
        assert_eq!(
            plugin_action(&ExtensionStatus::Installed(v1.clone()), None, false),
            PluginAction::Installed
        );
        assert_eq!(
            plugin_action(&ExtensionStatus::Installed(v1.clone()), Some(&v1), false),
            PluginAction::Installed
        );
        assert_eq!(
            plugin_action(&ExtensionStatus::Installed(v1), Some(&v2), false),
            PluginAction::Update(v2)
        );
        assert!(matches!(
            plugin_action(&ExtensionStatus::Installing, None, false),
            PluginAction::Busy(_)
        ));
        assert_eq!(
            plugin_action(&ExtensionStatus::NotInstalled, None, true),
            PluginAction::Failed
        );
    }
}
