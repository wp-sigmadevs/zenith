//! Pure row logic of the project switcher: badge text and colour, display paths, the
//! entry list.

use std::path::Path;

use project::ProjectGroupKey;
use util::paths::PathExt as _;
use workspace::RecentWorkspace;

pub use zenith_ui::avatar::badge_for;

/// `~/code/app` for paths under the home directory.
pub fn display_path(path: &Path) -> String {
    path.compact().to_string_lossy().into_owned()
}

/// One row of the switcher. `O` is what activating an open project needs.
pub enum Entry<O> {
    Open,
    Clone,
    Header(&'static str),
    OpenProject(ProjectGroupKey, O),
    Recent(RecentWorkspace),
    /// Footer rows; the switcher adds them after [`entries`].
    OpenRemote,
    More,
}

impl<O> Entry<O> {
    /// Identity of the row, stable while the list around it changes (element ids, selection).
    pub fn id(&self) -> u64 {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::hash::DefaultHasher::new();
        match self {
            Entry::Open => 0u8.hash(&mut hasher),
            Entry::Clone => 1u8.hash(&mut hasher),
            Entry::Header(title) => (2u8, title).hash(&mut hasher),
            Entry::OpenProject(key, _) => (3u8, key).hash(&mut hasher),
            Entry::Recent(project) => (4u8, project.project_group_key()).hash(&mut hasher),
            Entry::OpenRemote => 5u8.hash(&mut hasher),
            Entry::More => 6u8.hash(&mut hasher),
        }
        hasher.finish()
    }
}

/// Open…, Clone…, then the open projects, then recent projects without the open ones
/// (a section with no rows has no header).
pub fn entries<O>(
    open: Vec<(ProjectGroupKey, O)>,
    mut recent: Vec<RecentWorkspace>,
) -> Vec<Entry<O>> {
    recent.retain(|project| {
        !open
            .iter()
            .any(|(key, _)| *key == project.project_group_key())
    });
    let mut entries = vec![Entry::Open, Entry::Clone];
    if !open.is_empty() {
        entries.push(Entry::Header("Open Projects"));
        entries.extend(open.into_iter().map(|(key, o)| Entry::OpenProject(key, o)));
    }
    if !recent.is_empty() {
        entries.push(Entry::Header("Recent Projects"));
        entries.extend(recent.into_iter().map(Entry::Recent));
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use util::path_list::PathList;
    use workspace::{SerializedWorkspaceLocation, WorkspaceId};

    #[test]
    fn test_row_ids_follow_the_row_not_its_position() {
        let ids = |rows: &[Entry<u8>]| rows.iter().map(Entry::id).collect::<Vec<_>>();
        let few = entries(vec![(key("/code/a"), 1)], vec![recent(2, "/code/b")]);
        let more = entries(
            vec![(key("/code/a"), 1)],
            vec![recent(3, "/code/c"), recent(2, "/code/b")],
        );
        let (few, more) = (ids(&few), ids(&more));
        // `a` and `b` keep their ids when `c` lands above `b`.
        for id in &few {
            assert!(more.contains(id));
        }
        let mut unique = more.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), more.len());
    }

    #[test]
    fn test_display_path_compacts_home() {
        let home = util::paths::home_dir();
        assert_eq!(display_path(&home.join("code/app")), "~/code/app");
        assert_eq!(display_path(Path::new("/srv/app")), "/srv/app");
    }

    fn recent(id: i64, path: &str) -> RecentWorkspace {
        let paths = PathList::new(&[path]);
        RecentWorkspace {
            workspace_id: WorkspaceId::from_i64(id),
            location: SerializedWorkspaceLocation::Local,
            identity_paths: paths.clone(),
            paths,
            path_style: None,
            timestamp: Utc::now(),
        }
    }

    fn key(path: &str) -> ProjectGroupKey {
        ProjectGroupKey::new(None, PathList::new(&[path]))
    }

    fn shape(entries: &[Entry<u8>]) -> Vec<String> {
        entries
            .iter()
            .map(|entry| match entry {
                Entry::Open => "open".into(),
                Entry::Clone => "clone".into(),
                Entry::Header(title) => format!("# {title}"),
                Entry::OpenProject(key, o) => {
                    format!("open {} {o}", key.path_list().paths()[0].display())
                }
                Entry::Recent(project) => format!("recent {}", project.paths.paths()[0].display()),
                Entry::OpenRemote | Entry::More => "footer".into(),
            })
            .collect()
    }

    #[test]
    fn test_entries_drop_open_projects_from_recent() {
        let rows = entries(
            vec![(key("/code/a"), 1)],
            vec![recent(1, "/code/a"), recent(2, "/code/b")],
        );
        assert_eq!(
            shape(&rows),
            [
                "open",
                "clone",
                "# Open Projects",
                "open /code/a 1",
                "# Recent Projects",
                "recent /code/b"
            ]
        );
    }

    #[test]
    fn test_entries_without_recent_or_open_have_no_empty_header() {
        let rows = entries::<u8>(vec![], vec![recent(1, "/code/a")]);
        assert_eq!(
            shape(&rows),
            ["open", "clone", "# Recent Projects", "recent /code/a"]
        );
        let rows = entries(vec![(key("/code/a"), 1)], vec![recent(1, "/code/a")]);
        assert_eq!(
            shape(&rows),
            ["open", "clone", "# Open Projects", "open /code/a 1"]
        );
    }
}
