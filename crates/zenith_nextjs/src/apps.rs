//! Which folders of a project are Next.js apps: the root, or a folder below it that has a Next.js
//! config or a `package.json` asking for `next`. Folders come from the worktree listing only.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use zenith_php_tools::read_regular;

/// Folders between the worktree root and a `package.json` or config, at most.
pub(crate) const MAX_APP_DEPTH: usize = 5;

/// Most `package.json` files read per worktree; the shallowest first.
/// ponytail: a monorepo has tens. Raise it if one has hundreds of packages.
pub(crate) const MAX_MANIFESTS: usize = 500;

/// Most apps per worktree.
/// ponytail: nobody opens this many at once. Raise it if someone does.
pub(crate) const MAX_APPS: usize = 50;

/// A manifest is small; only this much of one is read.
pub(crate) const MANIFEST_MAX_BYTES: u64 = 1024 * 1024;

pub(crate) const CONFIG_FILES: [&str; 3] = ["next.config.js", "next.config.mjs", "next.config.ts"];

/// One Next.js app of a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextApp {
    pub dir: PathBuf,
    /// The folder below the worktree root, with unix separators; empty for the root itself.
    pub name: String,
    /// `major.minor` of the `next` it asks for, when that is a plain version.
    pub version: Option<String>,
}

/// Whether a worktree-relative path lies in installed or built files.
pub(crate) fn excluded(rel: &str) -> bool {
    rel.split('/')
        .any(|part| matches!(part, "node_modules" | ".next" | "vendor"))
}

/// The folder of a `package.json` or Next.js config that may make it an app (empty = the root).
pub(crate) fn marker_dir(rel: &str) -> Option<&str> {
    let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel));
    if name != "package.json" && !CONFIG_FILES.contains(&name) {
        return None;
    }
    (depth(dir) <= MAX_APP_DEPTH && !excluded(dir)).then_some(dir)
}

fn depth(dir: &str) -> usize {
    if dir.is_empty() {
        0
    } else {
        dir.split('/').count()
    }
}

/// The first `max` bytes of a regular file that lies inside `root`. A link that leads outside is
/// not followed, and pipes and devices are refused.
pub(crate) fn read_inside(root: &Path, path: &Path, max: u64) -> Option<Vec<u8>> {
    let real = path.canonicalize().ok()?;
    if !real.starts_with(root.canonicalize().ok()?) {
        return None;
    }
    read_regular(&real, max)
}

/// A `package.json` as JSON, with or without a UTF-8 byte order mark.
fn parse_manifest(manifest: &[u8]) -> serde_json::Result<serde_json::Value> {
    serde_json::from_slice(manifest.strip_prefix(b"\xef\xbb\xbf").unwrap_or(manifest))
}

/// The range `package.json` asks `next` in, from `dependencies` or `devDependencies`.
fn next_dependency(json: &serde_json::Value) -> Option<String> {
    ["dependencies", "devDependencies"]
        .iter()
        .find_map(|section| json.get(section)?.get("next"))
        .map(|range| range.as_str().unwrap_or_default().to_string())
}

/// `major.minor` (or `major`) of a plain version range such as `^15.1.0`. A tag, a workspace or
/// git reference and a compound range give nothing.
fn version_of(range: &str) -> Option<String> {
    let range = range.trim();
    let range = range.strip_prefix(['^', '~', '=', 'v']).unwrap_or(range);
    if range.contains(|character: char| character.is_whitespace() || character == '|') {
        return None;
    }
    let is_number = |part: &str| {
        !part.is_empty() && part.len() <= 4 && part.bytes().all(|byte| byte.is_ascii_digit())
    };
    let mut parts = range.split('.');
    let major = parts.next().filter(|part| is_number(part))?;
    match parts.next() {
        Some(minor) if is_number(minor) => Some(format!("{major}.{minor}")),
        None | Some("x" | "*") => Some(major.to_string()),
        Some(_) => None,
    }
}

/// The apps among `files` (worktree-relative, unix separators), shallowest first. `read` gets the
/// absolute path of a `package.json`.
pub(crate) fn find_apps<'a>(
    root: &Path,
    files: impl Iterator<Item = &'a str>,
    read: impl FnMut(&Path) -> Option<Vec<u8>>,
) -> Vec<NextApp> {
    find_apps_keeping(&[], root, files, read)
}

/// [`find_apps`] for a worktree looked at before. A `package.json` that does not parse (caught
/// half written) says nothing, so an app of `known` in that folder stays as it was.
pub(crate) fn find_apps_keeping<'a>(
    known: &[NextApp],
    root: &Path,
    files: impl Iterator<Item = &'a str>,
    mut read: impl FnMut(&Path) -> Option<Vec<u8>>,
) -> Vec<NextApp> {
    // Folder -> (has a config, has a package.json).
    let mut folders: BTreeMap<(usize, &str), (bool, bool)> = BTreeMap::new();
    for rel in files {
        if let Some(dir) = marker_dir(rel) {
            let folder = folders.entry((depth(dir), dir)).or_default();
            if rel.ends_with("package.json") {
                folder.1 = true;
            } else {
                folder.0 = true;
            }
        }
    }
    let mut apps = Vec::new();
    let mut manifests_read = 0;
    for ((_, name), (has_config, has_manifest)) in folders {
        if apps.len() == MAX_APPS {
            break;
        }
        let dir = if name.is_empty() {
            root.to_path_buf()
        } else {
            root.join(name)
        };
        let manifest = if has_manifest && manifests_read < MAX_MANIFESTS {
            manifests_read += 1;
            read(&dir.join("package.json")).map(|bytes| parse_manifest(&bytes))
        } else {
            None
        };
        let range = match manifest {
            Some(Ok(json)) => next_dependency(&json),
            Some(Err(_)) => {
                if let Some(app) = known.iter().find(|app| app.name == name) {
                    apps.push(app.clone());
                    continue;
                }
                None
            }
            None => None,
        };
        if has_config || range.is_some() {
            apps.push(NextApp {
                dir,
                name: name.to_string(),
                version: range.as_deref().and_then(version_of),
            });
        }
    }
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEXT: &str = r#"{"dependencies":{"next":"15.1.0"}}"#;

    /// Apps of a project whose every `package.json` holds `manifest`.
    fn apps(files: &[&str], manifest: &str) -> Vec<String> {
        find_apps(Path::new("/p"), files.iter().copied(), |_| {
            Some(manifest.as_bytes().to_vec())
        })
        .into_iter()
        .map(|app| app.name)
        .collect()
    }

    #[test]
    fn test_apps_come_from_a_manifest_or_a_config_in_their_folder() {
        assert_eq!(apps(&["apps/web/package.json"], NEXT), ["apps/web"]);
        assert_eq!(apps(&["apps/web/next.config.ts"], "{}"), ["apps/web"]);
        assert_eq!(
            apps(&["package.json"], r#"{"devDependencies":{"next":"15"}}"#),
            [""]
        );
        assert!(apps(&["lib/app/page.tsx"], NEXT).is_empty());
        assert!(apps(&["node_modules/x/package.json"], NEXT).is_empty());
        for manifest in [
            r#"{"name":"next"}"#,
            r#"{"dependencies":{"next-auth":"5"}}"#,
            "{}",
            "{\"dependencies\":{\"next\"",
        ] {
            assert!(apps(&["package.json"], manifest).is_empty(), "{manifest}");
        }
    }

    #[test]
    fn test_manifests_deeper_than_five_folders_are_not_looked_at() {
        assert_eq!(apps(&["a/b/c/d/e/package.json"], NEXT), ["a/b/c/d/e"]);
        assert!(apps(&["a/b/c/d/e/f/package.json"], NEXT).is_empty());
        assert!(apps(&["a/b/c/d/e/f/next.config.js"], NEXT).is_empty());
    }

    #[test]
    fn test_at_most_500_manifests_are_read_and_50_apps_kept() {
        let files: Vec<String> = (0..600).map(|n| format!("p{n}/package.json")).collect();
        let mut reads = 0;
        let found = find_apps(Path::new("/p"), files.iter().map(String::as_str), |_| {
            reads += 1;
            Some(b"{}".to_vec())
        });
        assert!(found.is_empty());
        assert_eq!(reads, 500);

        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        assert_eq!(apps(&files, NEXT).len(), 50);
    }

    #[test]
    fn test_versions_are_shown_only_when_plain() {
        for (range, version) in [
            ("^15.1.0", Some("15.1")),
            ("15.1", Some("15.1")),
            ("~15.1.3", Some("15.1")),
            ("15", Some("15")),
            ("latest", None),
            ("workspace:*", None),
            ("catalog:", None),
            ("git+https://example.com/next.git", None),
            (">=14 <16", None),
        ] {
            assert_eq!(version_of(range).as_deref(), version, "{range}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn test_a_manifest_linked_from_outside_the_project_is_not_read() {
        let (project, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(outside.path().join("package.json"), NEXT).unwrap();
        std::fs::write(project.path().join("real.json"), NEXT).unwrap();
        let manifest = project.path().join("package.json");
        let read = || read_inside(project.path(), &manifest, MANIFEST_MAX_BYTES);

        std::os::unix::fs::symlink(outside.path().join("package.json"), &manifest).unwrap();
        assert_eq!(read(), None);

        std::fs::remove_file(&manifest).unwrap();
        std::os::unix::fs::symlink(project.path().join("real.json"), &manifest).unwrap();
        assert_eq!(read().as_deref(), Some(NEXT.as_bytes()));
    }

    #[test]
    fn test_a_manifest_may_start_with_a_byte_order_mark() {
        assert_eq!(apps(&["package.json"], &format!("\u{feff}{NEXT}")), [""]);
    }

    #[test]
    fn test_a_manifest_is_read_up_to_1_mib() {
        let dir = tempfile::tempdir().unwrap();
        // Valid JSON of exactly `bytes` bytes that asks for `next`.
        let is_app = |bytes: usize| {
            let head = r#"{"dependencies":{"next":"15"},"pad":""#;
            let manifest = format!("{head}{}\"}}", "x".repeat(bytes - head.len() - 2));
            assert_eq!(manifest.len(), bytes);
            std::fs::write(dir.path().join("package.json"), manifest).unwrap();
            crate::NextJsIndex::is_nextjs_project(dir.path())
        };
        assert!(is_app(1024 * 1024));
        assert!(!is_app(1024 * 1024 + 1));
    }
}
