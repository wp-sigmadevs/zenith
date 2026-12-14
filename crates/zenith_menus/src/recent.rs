//! File > Open Recent: the recently opened projects spliced in above "Manage Projects…".

use std::path::{Path, PathBuf};

use gpui::{Menu, MenuItem, SharedString};
use schemars::JsonSchema;
use serde::Deserialize;
use util::{path_list::PathList, paths::PathExt as _};

use crate::bar_items::Extras;

/// How many projects the submenu lists.
pub(crate) const MAX_RECENT: usize = 10;

const FILE: &str = "File";
const OPEN_RECENT: &str = "Open Recent";
const OPEN: &str = "workspace::Open";

/// Opens a recent project: the folders of one entry in the Open Recent submenu, in one window.
///
/// Only the menu builds it; it carries the folders, so it is not a command to bind.
#[derive(Clone, PartialEq, Deserialize, JsonSchema, gpui::Action)]
#[action(namespace = zenith_menus)]
#[serde(deny_unknown_fields)]
pub struct OpenRecentProject {
    pub paths: Vec<PathBuf>,
}

/// The projects to list: this session's, newest first, then the stored ones not already
/// listed, without repeats or empty entries, at most `MAX_RECENT`.
pub(crate) fn visible(session: &[PathList], stored: &[PathList]) -> Vec<PathList> {
    let mut shown: Vec<PathList> = Vec::new();
    for list in session.iter().chain(stored) {
        if shown.len() == MAX_RECENT {
            break;
        }
        if !list.is_empty() && !shown.contains(list) {
            shown.push(list.clone());
        }
    }
    shown
}

/// One row label per project: its folder names joined by ", ". Two rows with the same label get
/// " — " and the first folder's path (home as `~`) so they can be told apart.
pub(crate) fn labels(list: &[PathList]) -> Vec<String> {
    let names: Vec<String> = list
        .iter()
        .map(|projects| {
            projects
                .ordered_paths()
                .map(|path| folder_name(path))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .collect();
    names
        .iter()
        .zip(list)
        .map(|(name, projects)| {
            let repeated = names.iter().filter(|other| *other == name).count() > 1;
            match projects.ordered_paths().next() {
                Some(first) if repeated => format!("{name} — {}", first.compact().display()),
                _ => name.clone(),
            }
        })
        .collect()
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Puts `list` and a separator at the top of File's "Open Recent" submenu, ahead of its
/// "Manage Projects…" row. With no projects nothing changes; a File menu with no such submenu
/// gets one right after Open.
pub(crate) fn fill(extras: &mut Extras, list: &[PathList]) {
    if list.is_empty() {
        return;
    }
    let Some((_, file)) = extras.iter_mut().find(|(menu, _)| *menu == FILE) else {
        return;
    };
    let rows = labels(list)
        .into_iter()
        .zip(list)
        .map(|(label, projects)| MenuItem::Action {
            name: SharedString::from(label),
            action: Box::new(OpenRecentProject {
                paths: projects.ordered_paths().cloned().collect(),
            }),
            os_action: None,
            checked: false,
            disabled: false,
        });
    let existing = file
        .iter()
        .position(|item| matches!(item, MenuItem::Submenu(menu) if menu.name == OPEN_RECENT));
    let Some(at) = existing else {
        let after_open = file
            .iter()
            .position(
                |item| matches!(item, MenuItem::Action { action, .. } if action.name() == OPEN),
            )
            .map_or(0, |open| open + 1);
        file.insert(
            after_open,
            MenuItem::submenu(Menu::new(OPEN_RECENT).items(rows)),
        );
        return;
    };
    if let Some(MenuItem::Submenu(submenu)) = file.get_mut(at) {
        let manage = std::mem::take(&mut submenu.items);
        let mut items: Vec<MenuItem> = rows.collect();
        if !manage.is_empty() {
            items.push(MenuItem::separator());
        }
        items.extend(manage);
        submenu.items = items;
    }
}
