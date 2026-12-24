//! The `zenith.sync` setting (plan UI-56 56.5a-2b).
//!
//! It belongs to this machine: the strip rule `zenith.sync` keeps it out of every upload and a
//! pull never changes it. Read it with `SyncSettings::get_global`; `get(Some(location))` would
//! look at a project's settings, which sync never uses.
use std::{ops::RangeInclusive, time::Duration};

use settings::{RegisterSetting, Settings, SettingsContent};

use crate::files::FileKind;

#[cfg(test)]
mod tests;

pub const DEFAULT_DEBOUNCE_SECONDS: u64 = 5;
/// Seconds of quiet after a local change before a sync starts; other values are clamped to this.
pub const DEBOUNCE_SECONDS: RangeInclusive<u64> = 2..=300;

#[derive(Clone, Copy, Debug, PartialEq, Eq, RegisterSetting)]
pub struct SyncSettings {
    pub enabled: bool,
    pub settings: bool,
    pub keymap: bool,
    pub snippets: bool,
    pub themes: bool,
    pub extensions: bool,
    pub debounce: Duration,
}

impl Settings for SyncSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let sync = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.sync.as_ref());
        let flag = |pick: fn(&settings::ZenithSyncSettingsContent) -> Option<bool>, default| {
            sync.and_then(pick).unwrap_or(default)
        };
        let seconds = sync
            .and_then(|sync| sync.debounce_seconds)
            .unwrap_or(DEFAULT_DEBOUNCE_SECONDS)
            .clamp(*DEBOUNCE_SECONDS.start(), *DEBOUNCE_SECONDS.end());
        Self {
            enabled: flag(|sync| sync.enabled, false),
            settings: flag(|sync| sync.settings, true),
            keymap: flag(|sync| sync.keymap, true),
            snippets: flag(|sync| sync.snippets, true),
            themes: flag(|sync| sync.themes, true),
            extensions: flag(|sync| sync.extensions, true),
            debounce: Duration::from_secs(seconds),
        }
    }
}

impl SyncSettings {
    /// Whether files of this kind take part. Templates never sync.
    pub fn syncs(&self, kind: FileKind) -> bool {
        match kind {
            FileKind::Settings => self.settings,
            FileKind::Keymap => self.keymap,
            FileKind::Snippet => self.snippets,
            FileKind::Theme => self.themes,
            FileKind::Template => false,
        }
    }
}
