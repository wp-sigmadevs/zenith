//! What the sync session shows the user (plan UI-56 56.5b-1): one `Status` and its exact text.
//!
//! Every text is a fixed string. Nothing a server, the Keychain or the file system said can reach
//! it, so no token, key or OS message can leak through a tooltip.
use std::time::Duration;

use chrono::{NaiveTime, Timelike as _};

#[cfg(test)]
mod tests;

/// A local time of day, shown as `HH:MM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockTime {
    hour: u8,
    minute: u8,
}

impl ClockTime {
    pub fn new(hour: u8, minute: u8) -> Self {
        Self { hour, minute }
    }
}

impl std::fmt::Display for ClockTime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

/// Something only the user can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeedsYou {
    SignIn,
    SignInAgain,
    StateDamaged,
    FinishSetup,
    Passphrase,
    KeychainNoAnswer,
    OtherAccount,
    /// A file changed on both sides; the user resolves it (56.6).
    Conflict,
    /// A pull would change settings that run commands; the user confirms (56.6).
    ConfirmExec,
    /// GitHub holds older settings than this Mac has seen.
    Rollback,
    /// The gist uses a newer format.
    UpdateZenith,
    GistGone,
    TooManyFiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Network,
    Unexpected,
    Keychain,
    StateUnreadable,
    /// The settings folder is missing or not a real folder.
    Folder,
    RemoteInvalid,
    KeptChanging,
    Backup,
    LocalWrite,
    TooLarge,
    StateWrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Off,
    Syncing,
    Ready,
    Synced(ClockTime),
    NeedsYou(NeedsYou),
    Failed(Failure),
    /// Nothing is sent before this local time; nothing retries on its own.
    RateLimited(ClockTime),
}

impl Status {
    /// `None` while sync is off: the status item is hidden.
    pub fn tooltip(&self) -> Option<String> {
        let text = match self {
            Self::Off => return None,
            Self::Syncing => "Syncing settings…".to_string(),
            Self::Ready => "Settings sync is on".to_string(),
            Self::Synced(time) => format!("Settings synced {time}"),
            Self::NeedsYou(need) => format!(
                "Settings sync needs you: {}",
                match need {
                    NeedsYou::SignIn => "sign in with GitHub",
                    NeedsYou::SignInAgain => "sign in to GitHub again",
                    NeedsYou::StateDamaged => "the sync state file is damaged",
                    NeedsYou::FinishSetup => "finish setting up sync",
                    NeedsYou::Passphrase => "enter your sync passphrase",
                    NeedsYou::KeychainNoAnswer => "the Keychain did not answer",
                    NeedsYou::OtherAccount => "this Mac syncs with a different GitHub account",
                    NeedsYou::Conflict => "resolve a sync conflict",
                    NeedsYou::ConfirmExec => "confirm settings that run commands",
                    NeedsYou::Rollback => "the settings on GitHub are older than this Mac's",
                    NeedsYou::UpdateZenith => "update Zenith to sync",
                    NeedsYou::GistGone => "the sync gist was not found",
                    NeedsYou::TooManyFiles => "more than 300 files to sync",
                }
            ),
            Self::Failed(failure) => format!(
                "Settings sync failed: {}",
                match failure {
                    Failure::Network => "could not reach GitHub",
                    Failure::Unexpected => "GitHub answered in an unexpected way",
                    Failure::Keychain => "the Keychain could not complete the request",
                    Failure::StateUnreadable => "could not read the sync state file",
                    Failure::Folder => "the settings folder is unavailable",
                    Failure::RemoteInvalid => "the settings on GitHub are not valid",
                    Failure::KeptChanging => "the settings on GitHub kept changing",
                    Failure::Backup => "could not back up your settings",
                    Failure::LocalWrite => "could not update your settings files",
                    Failure::TooLarge => "your settings are too large to sync",
                    Failure::StateWrite => "could not save the sync state file",
                }
            ),
            Self::RateLimited(time) => {
                format!("Settings sync paused: GitHub rate limit, try again after {time}")
            }
        };
        Some(text)
    }

    /// The text beside the icon; the same as the tooltip.
    pub fn label(&self) -> Option<String> {
        self.tooltip()
    }
}

/// The local time `retry_after` from `now`, rounded up to the next whole minute (a time of day:
/// the date is not shown).
pub fn rate_limit_time(now: NaiveTime, retry_after: Duration) -> ClockTime {
    const MINUTE_NANOS: u128 = 60 * 1_000_000_000;
    let since_midnight =
        u128::from(now.num_seconds_from_midnight()) * 1_000_000_000 + u128::from(now.nanosecond());
    let minutes = (since_midnight + retry_after.as_nanos()).div_ceil(MINUTE_NANOS) % (24 * 60);
    ClockTime::new((minutes / 60) as u8, (minutes % 60) as u8)
}
