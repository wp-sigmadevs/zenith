//! Rearranges upstream's menu bar into PhpStorm's order.

use gpui::{Menu, MenuItem, SharedString};

use crate::{bar_items::Extras, editor_menu::ALTERNATES};

const BAR: [&str; 12] = [
    "Zenith", "File", "Edit", "View", "Navigate", "Code", "Refactor", "Run", "Tools", "Git",
    "Window", "Help",
];

/// Upstream items with no use here: update checks, release notes and links to zed.dev, the
/// Zed repository and the feedback forms, and the collab panel. Install CLI stays in the app
/// menu (Tools also has it, as "Create Command Line Launcher…").
const DROP: &[&str] = &[
    "auto_update::Check",
    "auto_update::ViewReleaseNotesLocally",
    "feedback::EmailZed",
    "feedback::FileBugReport",
    "feedback::RequestFeature",
    "zed::OpenBrowser",
    "zed::OpenZedRepo",
    "collab_panel::ToggleFocus",
];

const COMMAND_PALETTE: &str = "command_palette::Toggle";
const ABOUT: &str = "zed::About";

/// Upstream menu bar plus the Tools menu, in PhpStorm order. `extras` lead their menus; where
/// one repeats an upstream item (same action name), that upstream item takes its place under the
/// extra's label, args intact (`claim`). Empty menus are left out, and no upstream action
/// survives except through the DROP list.
pub(crate) fn arrange(mut upstream: Vec<Menu>, tools: Menu, mut extras: Extras) -> Vec<Menu> {
    // A Zenith action that made it into the bar replaces its upstream twin (`ALTERNATES`).
    for (zenith, twin, _) in ALTERNATES {
        if extras.iter().any(|(_, items)| has_action(items, zenith)) {
            upstream
                .iter_mut()
                .find_map(|menu| take(&mut menu.items, twin));
        }
    }
    claim(&mut upstream, &mut extras);
    // The "Zenith" extras do not lead the app menu: they follow its About row.
    let mut after_about = extras
        .iter()
        .position(|(name, _)| *name == "Zenith")
        .map(|at| extras.remove(at).1)
        .unwrap_or_default();
    let mut bar: Vec<Menu> = BAR.iter().map(|name| Menu::new(*name)).collect();
    let mut extra = Vec::new();
    let mut help = Vec::new();
    for (index, menu) in upstream.into_iter().enumerate() {
        let is_app_menu = index == 0;
        let target = match (is_app_menu, &*menu.name) {
            (true, _) => "Zenith",
            (_, "Selection") => "Edit",
            (_, "Go") => "Navigate",
            (_, name) => name,
        };
        let mut items = Vec::new();
        for item in menu.items {
            let name = match &item {
                MenuItem::Action { action, .. } => action.name(),
                _ => "",
            };
            if DROP.contains(&name) {
                continue;
            } else if name == COMMAND_PALETTE {
                help.push(relabel(item, "Find Action…"));
            } else if is_app_menu {
                items.push(rename_zed(item));
                if name == ABOUT {
                    items.append(&mut after_about);
                }
            } else {
                items.push(item);
            }
        }
        match bar.iter_mut().find(|slot| slot.name == target) {
            Some(slot) => {
                if !slot.items.is_empty() {
                    slot.items.push(MenuItem::separator());
                }
                slot.items.extend(items);
                slot.disabled |= menu.disabled;
            }
            None => extra.push(Menu {
                name: menu.name,
                items,
                disabled: menu.disabled,
            }),
        }
    }
    let mut front: Vec<(&str, Vec<MenuItem>)> = vec![("Help", help)];
    front.extend(extras);
    for (name, moved) in front {
        if let Some(slot) = bar.iter_mut().find(|slot| slot.name == name) {
            // Moved items lead; a separator keeps each group apart from what was already there.
            let rest = std::mem::take(&mut slot.items);
            slot.items = moved;
            slot.items.push(MenuItem::separator());
            slot.items.extend(rest);
        }
    }
    if let Some(slot) = bar.iter_mut().find(|slot| slot.name == "Tools") {
        *slot = tools;
    }

    let mut arranged = Vec::new();
    for mut menu in bar {
        if menu.name == "Window" {
            arranged.append(&mut extra);
        }
        menu.items = tidy(std::mem::take(&mut menu.items));
        if !menu.items.is_empty() {
            arranged.push(menu);
        }
    }
    // Only when Window is empty and so was left out above.
    arranged.append(&mut extra);
    arranged
}

/// Upstream's Close Editor passes `close_pinned: true`, which no key is bound to, so macOS drew no
/// shortcut. Built without args the row is the cmd-w action, and leaves a pinned tab open.
const KEEPS_OWN_ARGS: &str = "pane::CloseActiveItem";

/// Replaces each extra action with the first upstream item of the same action name (menus in
/// order, submenus included), relabelled, so the extra keeps the upstream args and OS action. An
/// upstream submenu left with only separators is removed. `KEEPS_OWN_ARGS` rows only remove
/// the upstream item and stay as built.
fn claim(upstream: &mut [Menu], extras: &mut Extras) {
    for (_, items) in extras.iter_mut() {
        claim_items(upstream, items);
    }
}

fn has_action(items: &[MenuItem], name: &str) -> bool {
    items.iter().any(|item| match item {
        MenuItem::Submenu(submenu) => has_action(&submenu.items, name),
        _ => action_name(item) == name,
    })
}

fn claim_items(upstream: &mut [Menu], items: &mut [MenuItem]) {
    for item in items {
        if let MenuItem::Submenu(submenu) = &mut *item {
            claim_items(upstream, &mut submenu.items);
            continue;
        }
        let (key, Some(own)) = (action_name(item), label(item).cloned()) else {
            continue;
        };
        if let Some(taken) = upstream
            .iter_mut()
            .find_map(|menu| take(&mut menu.items, key))
        {
            if key != KEEPS_OWN_ARGS {
                *item = relabel(taken, &own);
            }
        }
    }
}

fn take(items: &mut Vec<MenuItem>, name: &str) -> Option<MenuItem> {
    for at in 0..items.len() {
        match items.get_mut(at) {
            Some(MenuItem::Action { action, .. }) if action.name() == name => {
                return Some(items.remove(at));
            }
            Some(MenuItem::Submenu(submenu)) => {
                if let Some(taken) = take(&mut submenu.items, name) {
                    if submenu
                        .items
                        .iter()
                        .all(|item| matches!(item, MenuItem::Separator))
                    {
                        items.remove(at);
                    }
                    return Some(taken);
                }
            }
            _ => {}
        }
    }
    None
}

/// Drops leading, trailing and repeated separators, in submenus too.
pub(crate) fn tidy(items: Vec<MenuItem>) -> Vec<MenuItem> {
    let mut out: Vec<MenuItem> = Vec::new();
    for mut item in items {
        if let MenuItem::Submenu(submenu) = &mut item {
            submenu.items = tidy(std::mem::take(&mut submenu.items));
        }
        let is_separator = matches!(item, MenuItem::Separator);
        let after_separator = matches!(out.last(), None | Some(MenuItem::Separator));
        if !(is_separator && after_separator) {
            out.push(item);
        }
    }
    if matches!(out.last(), Some(MenuItem::Separator)) {
        out.pop();
    }
    out
}

fn action_name(item: &MenuItem) -> &'static str {
    match item {
        MenuItem::Action { action, .. } => action.name(),
        _ => "",
    }
}

fn label(item: &MenuItem) -> Option<&SharedString> {
    match item {
        MenuItem::Action { name, .. } => Some(name),
        _ => None,
    }
}

fn relabel(item: MenuItem, label: &str) -> MenuItem {
    match item {
        MenuItem::Action {
            action,
            os_action,
            checked,
            disabled,
            ..
        } => MenuItem::Action {
            name: SharedString::from(label.to_string()),
            action,
            os_action,
            checked,
            disabled,
        },
        other => other,
    }
}

/// The app menu's "Zed" labels become "Zenith".
fn rename_zed(item: MenuItem) -> MenuItem {
    match item {
        MenuItem::Action {
            name,
            action,
            os_action,
            checked,
            disabled,
        } => MenuItem::Action {
            name: SharedString::from(name.replace("Zed", "Zenith")),
            action,
            os_action,
            checked,
            disabled,
        },
        other => other,
    }
}
