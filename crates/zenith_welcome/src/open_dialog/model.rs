//! What the path field asks the file system, and what it answers.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use fs::Fs;
use gpui::{AppContext as _, AsyncApp};
use project::{DirectoryItem, DirectoryLister};
use util::paths::PathStyle;

use crate::detect::Framework;

/// Why the typed path cannot be listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Missing,
    IsFile,
    NotAllowed,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Answer {
    /// Nothing typed.
    Empty,
    /// The typed path is a folder.
    Found {
        folder: PathBuf,
        /// The path as typed, without a final slash.
        shown: String,
        folders: Vec<String>,
        files: Vec<String>,
    },
    /// Half a name: the folders next to it that start with it.
    Partial {
        /// The typed text up to and including its last slash.
        base: String,
        shown: String,
        folders: Vec<String>,
        /// The half name starts with a dot, so hidden folders were asked for.
        dotted: bool,
    },
    Failed {
        failure: Failure,
        shown: String,
    },
}

impl Answer {
    /// What a row name is appended to.
    pub(super) fn base(&self) -> String {
        match self {
            Answer::Found { shown, .. } if shown.ends_with('/') => shown.clone(),
            Answer::Found { shown, .. } => format!("{shown}/"),
            Answer::Partial { base, .. } => base.clone(),
            Answer::Empty | Answer::Failed { .. } => String::new(),
        }
    }

    /// The folder rows to draw, without the typed folder's own row.
    pub(super) fn rows(&self, show_hidden: bool) -> Vec<&str> {
        let (folders, all) = match self {
            Answer::Found { folders, .. } => (folders, show_hidden),
            Answer::Partial {
                folders, dotted, ..
            } => (folders, show_hidden || *dotted),
            Answer::Empty | Answer::Failed { .. } => return Vec::new(),
        };
        folders
            .iter()
            .filter(|name| all || !name.starts_with('.'))
            .map(String::as_str)
            .collect()
    }
}

/// The file that says what kind of project a folder is, when it is one of `files`.
pub(super) fn marker(framework: Framework, files: &[String]) -> Option<&'static str> {
    let candidates: &[&str] = match framework {
        Framework::Laravel => &["composer.json"],
        Framework::WordPress => &["wp-config.php", "style.css"],
        Framework::NextJs => &["next.config.js", "next.config.mjs", "next.config.ts"],
        Framework::Node => &["package.json"],
    };
    candidates
        .iter()
        .find(|candidate| files.iter().any(|file| file == *candidate))
        .copied()
}

/// A failed listing is named by what is at the path: macOS reports `read_dir` errors as a
/// type `std::io::Error` does not match.
async fn classify(fs: &dyn Fs, path: &Path) -> Failure {
    match fs.metadata(path).await {
        Ok(Some(metadata)) if metadata.is_dir => Failure::NotAllowed,
        // A link that leads nowhere, or to itself, is reported as the link.
        Ok(Some(metadata)) if metadata.is_symlink && fs.canonicalize(path).await.is_err() => {
            Failure::Missing
        }
        Ok(Some(_)) => Failure::IsFile,
        Ok(None) => Failure::Missing,
        Err(_) => Failure::NotAllowed,
    }
}

fn split(items: Vec<DirectoryItem>) -> (Vec<String>, Vec<String>) {
    let (mut folders, mut files) = (Vec::new(), Vec::new());
    for item in items {
        let name = item.path.to_string_lossy().into_owned();
        if item.is_dir {
            folders.push(name);
        } else {
            files.push(name);
        }
    }
    folders.sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
    (folders, files)
}

fn without_final_slash(typed: &str) -> String {
    let trimmed = typed.trim_end_matches('/');
    if trimmed.is_empty() && !typed.is_empty() {
        "/".into()
    } else {
        trimmed.into()
    }
}

/// Lists the typed path; only if that fails, and nothing is there, lists its parent for
/// folders starting with the last name.
pub(super) async fn read(
    lister: DirectoryLister,
    fs: Arc<dyn Fs>,
    typed: String,
    cx: AsyncApp,
) -> Answer {
    if typed.is_empty() {
        return Answer::Empty;
    }
    let (path, style) = cx.update(|cx| {
        (
            lister.resolve_tilde(&typed, cx).into_owned(),
            lister.path_style(cx),
        )
    });
    let shown = without_final_slash(&typed);
    let missing = |shown| Answer::Failed {
        failure: Failure::Missing,
        shown,
    };
    // A relative path would be read from the app's working directory.
    if !Path::new(&path).is_absolute() {
        return missing(shown);
    }
    let list = |path: String| cx.update(|cx| lister.list_directory(path, cx));
    if let Ok(items) = list(path.clone()).await {
        // `..` and links are resolved: what opens is the folder that was listed.
        let Ok(folder) = fs.canonicalize(Path::new(&path)).await else {
            let failure = classify(fs.as_ref(), Path::new(&path)).await;
            return Answer::Failed { failure, shown };
        };
        let (folders, files) = cx.background_spawn(async move { split(items) }).await;
        return Answer::Found {
            folder,
            shown,
            folders,
            files,
        };
    }
    match classify(fs.as_ref(), Path::new(&path)).await {
        Failure::Missing => {}
        failure => return Answer::Failed { failure, shown },
    }
    let (parent, half) = get_dir_and_suffix(path, style);
    if half.is_empty() {
        return missing(shown);
    }
    let Ok(items) = list(parent).await else {
        return missing(shown);
    };
    let lowercase = half.to_lowercase();
    let folders = cx
        .background_spawn(async move {
            let mut folders = split(items).0;
            folders.retain(|name| name.to_lowercase().starts_with(&lowercase));
            folders
        })
        .await;
    if folders.is_empty() {
        return missing(shown);
    }
    Answer::Partial {
        // The typed form, so that `~` stays `~`.
        base: typed
            .rfind('/')
            .map_or_else(String::new, |slash| typed[..=slash].to_string()),
        shown,
        folders,
        dotted: half.starts_with('.'),
    }
}

/// Copied from `open_path_prompt`, where it is private.
fn get_dir_and_suffix(query: String, path_style: PathStyle) -> (String, String) {
    match path_style {
        PathStyle::Unix => {
            let (mut dir, suffix) = if let Some(index) = query.rfind('/') {
                (query[..index].to_string(), query[index + 1..].to_string())
            } else {
                (query, String::new())
            };
            if !dir.ends_with('/') {
                dir.push('/');
            }
            (dir, suffix)
        }
        PathStyle::Windows => {
            let last_sep = query.rfind('\\').into_iter().chain(query.rfind('/')).max();
            let (mut dir, suffix) = if let Some(index) = last_sep {
                (
                    query[..index + 1].to_string(),
                    query[index + 1..].to_string(),
                )
            } else {
                (query, String::new())
            };
            let is_relative = dir == "./" || dir == ".\\";
            if dir.len() < 3 && !is_relative {
                dir = "C:\\".to_string();
            }
            (dir, suffix)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_dir_and_suffix_with_windows_style() {
        let (dir, suffix) = get_dir_and_suffix("".into(), PathStyle::Windows);
        assert_eq!(dir, "C:\\");
        assert_eq!(suffix, "");

        let (dir, suffix) = get_dir_and_suffix("C:".into(), PathStyle::Windows);
        assert_eq!(dir, "C:\\");
        assert_eq!(suffix, "");

        let (dir, suffix) = get_dir_and_suffix("C:\\".into(), PathStyle::Windows);
        assert_eq!(dir, "C:\\");
        assert_eq!(suffix, "");

        let (dir, suffix) = get_dir_and_suffix("C:\\Use".into(), PathStyle::Windows);
        assert_eq!(dir, "C:\\");
        assert_eq!(suffix, "Use");

        let (dir, suffix) =
            get_dir_and_suffix("C:\\Users\\Junkui\\Docum".into(), PathStyle::Windows);
        assert_eq!(dir, "C:\\Users\\Junkui\\");
        assert_eq!(suffix, "Docum");

        let (dir, suffix) =
            get_dir_and_suffix("C:\\Users\\Junkui\\Documents".into(), PathStyle::Windows);
        assert_eq!(dir, "C:\\Users\\Junkui\\");
        assert_eq!(suffix, "Documents");

        let (dir, suffix) =
            get_dir_and_suffix("C:\\Users\\Junkui\\Documents\\".into(), PathStyle::Windows);
        assert_eq!(dir, "C:\\Users\\Junkui\\Documents\\");
        assert_eq!(suffix, "");

        let (dir, suffix) = get_dir_and_suffix("C:\\root\\.".into(), PathStyle::Windows);
        assert_eq!(dir, "C:\\root\\");
        assert_eq!(suffix, ".");

        let (dir, suffix) = get_dir_and_suffix("C:\\root\\..".into(), PathStyle::Windows);
        assert_eq!(dir, "C:\\root\\");
        assert_eq!(suffix, "..");

        let (dir, suffix) = get_dir_and_suffix("C:\\root\\.hidden".into(), PathStyle::Windows);
        assert_eq!(dir, "C:\\root\\");
        assert_eq!(suffix, ".hidden");

        let (dir, suffix) = get_dir_and_suffix("C:/root/".into(), PathStyle::Windows);
        assert_eq!(dir, "C:/root/");
        assert_eq!(suffix, "");

        let (dir, suffix) = get_dir_and_suffix("C:/root/Use".into(), PathStyle::Windows);
        assert_eq!(dir, "C:/root/");
        assert_eq!(suffix, "Use");

        let (dir, suffix) = get_dir_and_suffix("C:\\root/Use".into(), PathStyle::Windows);
        assert_eq!(dir, "C:\\root/");
        assert_eq!(suffix, "Use");

        let (dir, suffix) = get_dir_and_suffix("C:/root\\.hidden".into(), PathStyle::Windows);
        assert_eq!(dir, "C:/root\\");
        assert_eq!(suffix, ".hidden");
    }

    #[test]
    fn test_get_dir_and_suffix_with_posix_style() {
        let (dir, suffix) = get_dir_and_suffix("".into(), PathStyle::Unix);
        assert_eq!(dir, "/");
        assert_eq!(suffix, "");

        let (dir, suffix) = get_dir_and_suffix("/".into(), PathStyle::Unix);
        assert_eq!(dir, "/");
        assert_eq!(suffix, "");

        let (dir, suffix) = get_dir_and_suffix("/Use".into(), PathStyle::Unix);
        assert_eq!(dir, "/");
        assert_eq!(suffix, "Use");

        let (dir, suffix) = get_dir_and_suffix("/Users/Junkui/Docum".into(), PathStyle::Unix);
        assert_eq!(dir, "/Users/Junkui/");
        assert_eq!(suffix, "Docum");

        let (dir, suffix) = get_dir_and_suffix("/Users/Junkui/Documents".into(), PathStyle::Unix);
        assert_eq!(dir, "/Users/Junkui/");
        assert_eq!(suffix, "Documents");

        let (dir, suffix) = get_dir_and_suffix("/Users/Junkui/Documents/".into(), PathStyle::Unix);
        assert_eq!(dir, "/Users/Junkui/Documents/");
        assert_eq!(suffix, "");

        let (dir, suffix) = get_dir_and_suffix("/root/.".into(), PathStyle::Unix);
        assert_eq!(dir, "/root/");
        assert_eq!(suffix, ".");

        let (dir, suffix) = get_dir_and_suffix("/root/..".into(), PathStyle::Unix);
        assert_eq!(dir, "/root/");
        assert_eq!(suffix, "..");

        let (dir, suffix) = get_dir_and_suffix("/root/.hidden".into(), PathStyle::Unix);
        assert_eq!(dir, "/root/");
        assert_eq!(suffix, ".hidden");
    }

    #[test]
    fn marker_is_named_only_when_the_folder_has_it() {
        let files = ["composer.json".to_string(), "style.css".to_string()];
        assert_eq!(marker(Framework::Laravel, &files), Some("composer.json"));
        assert_eq!(marker(Framework::WordPress, &files), Some("style.css"));
        assert_eq!(marker(Framework::Node, &files), None);
    }
}
