//! Follows a path one link at a time.

use std::{
    collections::VecDeque,
    ffi::OsString,
    fs,
    path::{Component, Path, PathBuf},
};

/// More links than this on the way are a loop, for macOS too.
const MAX_LINKS: usize = 32;

/// Where an absolute `path` leads, whether or not anything is there, and every link on the way:
/// also the ones that another link leads through. No other link is on the way to one of them.
pub fn follow_links(path: &Path) -> (PathBuf, Vec<PathBuf>) {
    let parts = |path: &Path| {
        path.components()
            .map(|part| part.as_os_str().to_os_string())
            .collect::<VecDeque<OsString>>()
    };
    let mut rest = parts(path);
    let mut real = PathBuf::new();
    let mut links = Vec::new();
    while let Some(part) = rest.pop_front() {
        if part == Component::ParentDir.as_os_str() {
            real.pop();
            continue;
        }
        // The root replaces what is there, so an absolute target starts over.
        let next = real.join(&part);
        match fs::read_link(&next) {
            Ok(target) if links.len() < MAX_LINKS => {
                links.push(next);
                let mut target = parts(&target);
                target.append(&mut rest);
                rest = target;
            }
            // Not every link can be read, and then it is not known where it leads.
            Err(_) if next.is_symlink() => {
                links.push(next.clone());
                real = next;
            }
            _ => real = next,
        }
    }
    (real, links)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn every_link_on_the_way_is_found() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("a/b")).unwrap();
        symlink("b/../b", root.join("a/relative")).unwrap();
        symlink(root.join("a/relative"), root.join("absolute")).unwrap();
        symlink("loop", root.join("loop")).unwrap();

        let (real, links) = follow_links(&root.join("absolute/../b/missing/file"));
        assert_eq!(real, root.join("a/b/missing/file"));
        assert_eq!(links, [root.join("absolute"), root.join("a/relative")]);
        assert_eq!(follow_links(&root.join("loop")).1.len(), MAX_LINKS);

        // macOS can keep a link from being read.
        #[cfg(target_os = "macos")]
        #[allow(clippy::disallowed_methods, reason = "a test may block")]
        {
            let link = root.join("a/relative");
            let changed = std::process::Command::new("/bin/chmod")
                .args(["-h", "000"])
                .arg(&link)
                .status()
                .unwrap();
            assert!(changed.success());
            assert!(follow_links(&link.join("file")).1.contains(&link));
        }
    }
}
