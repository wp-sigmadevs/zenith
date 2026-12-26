//! About Zenith (UI-13). Chunk 13.1: the window, the version stamp and the licences link.
//! 13.3 adds the update check (`check`), its schedule (`schedule`) and the settings.

mod check;
mod fallback;
mod install;
mod schedule;
mod updated;
mod whats_new;
mod window;

pub mod feed;
pub mod notes;

pub use whats_new::WhatsNew;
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
        CheckForUpdates,
        /// Downloads and installs the available Zenith update.
        InstallUpdate,
        /// Restarts Zenith to finish installing the update.
        RestartToUpdate
    ]
);

/// The running version as a release, or `None` for a development build: `"dev"`, anything that
/// is not semver, and CI's non-tag builds `0.0.0-dev.g<sha7>`. Those have nothing to compare.
pub(crate) fn release_version(version: &str) -> Option<semver::Version> {
    semver::Version::parse(version)
        .ok()
        .filter(|v| !v.pre.as_str().starts_with("dev"))
}

/// Whether betas are offered to `version` while `zenith.updates.beta` is unset.
pub fn offers_betas_by_default(version: &str) -> bool {
    check::effective_beta(None, release_version(version).as_ref())
}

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
    check::Updater::global_or_init(ZENITH_VERSION, cx);
    cx.on_action(|_: &CheckForUpdates, cx| {
        window::open(cx);
        let updater = check::Updater::global_or_init(ZENITH_VERSION, cx);
        updater.update(cx, |updater, cx| updater.check_manual(cx));
    });
    // Always opens About, so the card (and the progress) is on screen. Only an offered or failed
    // update starts an install, through the same call as the card's button; otherwise nothing more
    // happens. Restart does nothing unless an update is installed.
    cx.on_action(|_: &InstallUpdate, cx| {
        window::open(cx);
        let updater = check::Updater::global_or_init(ZENITH_VERSION, cx);
        updater.update(cx, |updater, cx| updater.install_available(cx));
    });
    cx.on_action(|_: &RestartToUpdate, cx| check::restart_now(cx));
    cx.on_action(|_: &WhatsNew, cx| whats_new::show(cx));
    updated::init(ZENITH_VERSION, updated::ran_before(cx), cx);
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
    fn test_dev_builds_are_not_releases() {
        for version in [
            "dev",
            "",
            "not-semver",
            "0.0.0-dev.7f63d1b",
            "0.0.0-dev.g0123456",
            "0.1.0-dev.1",
            "1.2.3-devel",
        ] {
            assert_eq!(release_version(version), None, "{version}");
        }
        for version in ["0.1.0", "0.1.0-alpha.1", "0.2.0-beta.3", "1.0.0-rc.1"] {
            assert_eq!(
                release_version(version),
                semver::Version::parse(version).ok(),
                "{version}"
            );
        }
    }

    #[test]
    fn test_version_info() {
        assert_eq!(
            version_info("0.1.0-alpha.1", Some("7f63d1bae6"), "1.32.0", "15.4"),
            "Zenith 0.1.0-alpha.1\nBuild: 7f63d1bae6\nBased on Zed 1.32.0\nmacOS 15.4"
        );
    }
}
