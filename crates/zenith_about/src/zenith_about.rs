//! About Zenith (UI-13). Chunk 13.1: the window, the version stamp and the licences link.
//! No network and no update checks yet; the Check button is inert until 13.3.

mod window;

pub mod feed;

pub use window::AboutWindow;

use gpui::App;

/// The Zenith release version, stamped by CI through the `ZENITH_VERSION` environment variable
/// at build time. A local build has none and reads `"dev"`.
pub const ZENITH_VERSION: &str = match option_env!("ZENITH_VERSION") {
    Some(v) => v,
    None => "dev",
};

gpui::actions!(
    zenith_about,
    [
        /// Checks GitHub Releases for a newer Zenith.
        CheckForUpdates
    ]
);

/// `"Alpha"` or `"Beta"` for a pre-release of that kind, `None` for a stable release, a dev
/// build or any other string.
pub fn release_tag_label(version: &str) -> Option<&'static str> {
    let pre = semver::Version::parse(version).ok()?.pre;
    match pre.as_str().split('.').next()? {
        "alpha" => Some("Alpha"),
        "beta" => Some("Beta"),
        _ => None,
    }
}

/// The text Copy Version Info puts on the clipboard.
pub fn version_info(version: &str, sha: Option<&str>, zed_version: &str, os: &str) -> String {
    let mut text = format!("Zenith {version}");
    if let Some(sha) = sha {
        text.push_str(&format!("\nBuild: {sha}"));
    }
    // ponytail: macOS only, like the rest of the fork; `os` is the bare version number.
    text.push_str(&format!("\nBased on Zed {zed_version}\nmacOS {os}"));
    text
}

/// Must run after `zed::init`, so its `About` listener is the newest and runs first.
pub fn init(cx: &mut App) {
    cx.on_action(|_: &zed_actions::About, cx| {
        window::open(cx);
        cx.stop_propagation();
    });
    // 13.3 turns this into a real check; until then it only brings About to the front.
    cx.on_action(|_: &CheckForUpdates, cx| window::open(cx));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_release_tag_label() {
        assert_eq!(release_tag_label("0.1.0-alpha.1"), Some("Alpha"));
        assert_eq!(release_tag_label("0.2.0-beta.3"), Some("Beta"));
        assert_eq!(release_tag_label("1.0.0"), None);
        assert_eq!(release_tag_label("dev"), None);
    }

    #[test]
    fn test_version_info() {
        assert_eq!(
            version_info("0.1.0-alpha.1", Some("7f63d1bae6"), "1.32.0", "15.4"),
            "Zenith 0.1.0-alpha.1\nBuild: 7f63d1bae6\nBased on Zed 1.32.0\nmacOS 15.4"
        );
    }
}
