//! Checks for a pulled file before it is written (plan UI-56 56.5a-2b): the app's own parser
//! must accept the text, or the file is left alone this run. Passed to the engine as
//! `PlanOptions.validate`.
use std::borrow::Cow;

use serde_json::Value;
use settings::{
    KeymapFile, ParseStatus, RootUserSettings, UserSettingsContent, parse_json_with_comments,
};

use crate::files::FileKind;

#[cfg(test)]
mod tests;

/// Whether the app would load `text` as a file of this kind without an error.
///
/// Settings are strict: an empty file is `{}`, and any field error refuses the file (the store
/// would load the rest and report the error, but a pulled file is not written half-valid).
/// Templates never sync, so a template is never valid.
pub fn validate_pulled(kind: FileKind, text: &str) -> bool {
    match kind {
        // The app migrates a file before it parses it, so the migrated text is what must load.
        // Only the truly empty file is `{}`: blank text is a parse error to the app.
        FileKind::Settings => {
            text.is_empty() || effective_text(kind, text).is_some_and(|text| valid_settings(&text))
        }
        FileKind::Keymap => {
            effective_text(kind, text).is_some_and(|text| KeymapFile::parse(&text).is_ok())
        }
        FileKind::Snippet | FileKind::Theme => parses_to_object(text),
        FileKind::Template => false,
    }
}

/// The text the app runs with: `text` after its own migration (`migrator`, as the settings store
/// does before it parses). `None` when the migration fails; its error text is dropped.
pub(crate) fn effective_text(kind: FileKind, text: &str) -> Option<Cow<'_, str>> {
    let migrated = match kind {
        FileKind::Settings => migrator::migrate_settings(text),
        FileKind::Keymap => migrator::migrate_keymap(text),
        FileKind::Snippet | FileKind::Theme | FileKind::Template => {
            return Some(Cow::Borrowed(text));
        }
    };
    migrated
        .ok()
        .map(|migrated| migrated.map_or(Cow::Borrowed(text), Cow::Owned))
}

fn valid_settings(text: &str) -> bool {
    let (content, status) = UserSettingsContent::parse_json(text);
    if content.is_none() {
        // A hard failure returns before the parser's error list is switched off. Left on, the
        // next strict parse on this thread would quietly recover from field errors.
        UserSettingsContent::parse_json("{}");
        return false;
    }
    matches!(status, ParseStatus::Success)
}

fn parses_to_object(text: &str) -> bool {
    parse_json_with_comments::<Value>(text).is_ok_and(|value| value.is_object())
}
