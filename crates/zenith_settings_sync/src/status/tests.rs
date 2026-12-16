use chrono::NaiveTime;

use super::*;

fn at(hour: u32, minute: u32, second: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(hour, minute, second).unwrap()
}

#[test]
fn status_tooltips_are_exact() {
    let rows = [
        (Status::Off, None),
        (Status::Syncing, Some("Syncing settings…")),
        (Status::Ready, Some("Settings sync is on")),
        (
            Status::Synced(ClockTime::new(12, 4)),
            Some("Settings synced 12:04"),
        ),
        (
            Status::NeedsYou(NeedsYou::SignIn),
            Some("Settings sync needs you: sign in with GitHub"),
        ),
        (
            Status::NeedsYou(NeedsYou::StateDamaged),
            Some("Settings sync needs you: the sync state file is damaged"),
        ),
        (
            Status::NeedsYou(NeedsYou::FinishSetup),
            Some("Settings sync needs you: finish setting up sync"),
        ),
        (
            Status::NeedsYou(NeedsYou::Passphrase),
            Some("Settings sync needs you: enter your sync passphrase"),
        ),
        (
            Status::NeedsYou(NeedsYou::KeychainNoAnswer),
            Some("Settings sync needs you: the Keychain did not answer"),
        ),
        (
            Status::NeedsYou(NeedsYou::SignInAgain),
            Some("Settings sync needs you: sign in to GitHub again"),
        ),
        (
            Status::Failed(Failure::Network),
            Some("Settings sync failed: could not reach GitHub"),
        ),
        (
            Status::Failed(Failure::Unexpected),
            Some("Settings sync failed: GitHub answered in an unexpected way"),
        ),
        (
            Status::Failed(Failure::Keychain),
            Some("Settings sync failed: the Keychain could not complete the request"),
        ),
        (
            Status::Failed(Failure::StateUnreadable),
            Some("Settings sync failed: could not read the sync state file"),
        ),
        (
            Status::RateLimited(ClockTime::new(12, 31)),
            Some("Settings sync paused: GitHub rate limit, try again after 12:31"),
        ),
    ];
    for (status, text) in rows {
        assert_eq!(status.tooltip().as_deref(), text, "{status:?}");
        assert_eq!(status.label(), status.tooltip(), "{status:?}");
        assert!(
            !status.tooltip().unwrap_or_default().contains("Zed"),
            "{status:?}"
        );
    }
}

#[test]
fn rate_limit_time_rounds_up() {
    let rows = [
        (at(12, 29, 0), 120, ClockTime::new(12, 31)),
        (at(12, 29, 1), 120, ClockTime::new(12, 32)),
        (at(23, 59, 30), 60, ClockTime::new(0, 1)),
        (at(12, 29, 0), 3600, ClockTime::new(13, 29)),
    ];
    for (now, seconds, expected) in rows {
        assert_eq!(
            rate_limit_time(now, Duration::from_secs(seconds)),
            expected,
            "{now} + {seconds} s"
        );
    }
}

#[test]
fn account_texts_are_exact() {
    use crate::keychain::SIGNED_OUT_TEXT;

    const OTHER: &str = "Settings sync needs you: this Mac syncs with a different GitHub account";
    let status = Status::NeedsYou(NeedsYou::OtherAccount);
    assert_eq!(status.tooltip().as_deref(), Some(OTHER));
    assert_eq!(status.label(), status.tooltip());
    assert_eq!(
        SIGNED_OUT_TEXT,
        "Signed out. Zenith removed the GitHub token and the sync key from this Mac's Keychain. To revoke the token on GitHub too, remove Zenith at github.com/settings/applications."
    );
    assert!(!OTHER.contains("Zed") && !SIGNED_OUT_TEXT.contains("Zed"));
}
