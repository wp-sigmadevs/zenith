//! The decrypted payload: the files and extensions that sync (plan UI-56 §4.3).
//!
//! The payload is untrusted input (anyone with the passphrase and the gist can write it), so
//! `parse_payload` checks the size before parsing, refuses unknown fields and duplicate paths,
//! and re-checks every path, size and hash. `Payload::build` runs the same checks, so this module
//! never makes a payload that its own parser would refuse. Error messages are fixed text; a path
//! appears in one only after it passed `check_path`.
use std::collections::{BTreeMap, HashSet};
use std::fmt;

use chrono::{DateTime, Utc};

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::envelope::MAX_PLAINTEXT_BYTES;
use crate::files::{MAX_FILE_BYTES, MAX_FILES, check_extension_ids, check_path};
use crate::state::sha256_hex;

#[cfg(test)]
mod tests;

/// `YYYY-MM-DDTHH:MM:SSZ`.
const WRITTEN_AT_LEN: usize = 20;
/// First 8 hex characters of the hostname hash.
const MACHINE_LEN: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PayloadError {
    #[error("Synced settings are too large")]
    TooLarge,
    /// The position only: the parser's own message can quote remote text.
    #[error("Synced settings are not valid (line {line}, column {column})")]
    Malformed { line: usize, column: usize },
    #[error("A synced file has a name that is not allowed")]
    BadPath,
    #[error("Two synced files have the same name")]
    DuplicatePath,
    #[error("Too many synced files")]
    TooManyFiles,
    #[error("{0} is too large to sync")]
    FileTooLarge(String),
    #[error("{0} failed its integrity check")]
    ShaMismatch(String),
    #[error("The synced extension list is not valid")]
    BadExtensions,
    #[error("Invalid {0} in the synced settings")]
    BadField(&'static str),
    #[error("Synced settings could not be written")]
    Encode,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
struct FileEntry {
    sha256: String,
    text: String,
}

/// Fields are private: every value passed `validate`.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Payload {
    written_at: String,
    machine: String,
    files: BTreeMap<String, FileEntry>,
    extensions: Vec<String>,
}

/// Lengths only: file text is user data (and may hold a secret the strip pass missed).
impl fmt::Debug for Payload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Payload")
            .field("files", &self.files.len())
            .field(
                "text_bytes",
                &self
                    .files
                    .values()
                    .map(|file| file.text.len())
                    .sum::<usize>(),
            )
            .field("extensions", &self.extensions.len())
            .finish()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    sha256: String,
    text: String,
}

/// The `files` object as written, in order and with repeats: serde's own map types keep the last
/// of two equal keys silently.
struct RawFiles(Vec<(String, RawFile)>);

impl<'de> Deserialize<'de> for RawFiles {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FilesVisitor;
        impl<'de> Visitor<'de> for FilesVisitor {
            type Value = RawFiles;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a map of files")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawFiles, A::Error> {
                let mut files = Vec::new();
                while let Some(entry) = map.next_entry::<String, RawFile>()? {
                    files.push(entry);
                }
                Ok(RawFiles(files))
            }
        }
        deserializer.deserialize_map(FilesVisitor)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPayload {
    written_at: String,
    machine: String,
    files: RawFiles,
    extensions: Vec<String>,
}

/// Parses untrusted decrypted bytes. The size cap runs before any JSON parse.
pub fn parse_payload(bytes: &[u8]) -> Result<Payload, PayloadError> {
    if bytes.len() > MAX_PLAINTEXT_BYTES {
        return Err(PayloadError::TooLarge);
    }
    let raw: RawPayload = serde_json::from_slice(bytes).map_err(|err| PayloadError::Malformed {
        line: err.line(),
        column: err.column(),
    })?;
    let files = raw
        .files
        .0
        .into_iter()
        .map(|(path, file)| (path, file.sha256, file.text))
        .collect();
    validate(raw.written_at, raw.machine, files, raw.extensions)
}

impl Payload {
    /// Builds a payload from stripped file texts, hashing each. Runs the checks the parser runs,
    /// and refuses a payload whose serialised form would exceed the parser's size cap.
    pub fn build(
        written_at: &str,
        machine: &str,
        files: BTreeMap<String, String>,
        extensions: Vec<String>,
    ) -> Result<Self, PayloadError> {
        let files = files
            .into_iter()
            .map(|(path, text)| {
                let sha256 = sha256_hex(&text);
                (path, sha256, text)
            })
            .collect();
        let payload = validate(
            written_at.to_string(),
            machine.to_string(),
            files,
            extensions,
        )?;
        payload.to_bytes()?;
        Ok(payload)
    }

    /// The JSON bytes to encrypt. Never longer than `parse_payload` accepts.
    pub fn to_bytes(&self) -> Result<Vec<u8>, PayloadError> {
        let bytes = serde_json::to_vec(self).map_err(|_| PayloadError::Encode)?;
        if bytes.len() > MAX_PLAINTEXT_BYTES {
            return Err(PayloadError::TooLarge);
        }
        Ok(bytes)
    }

    /// The text of a synced file, if the payload holds it.
    pub fn text(&self, path: &str) -> Option<&str> {
        self.files.get(path).map(|file| file.text.as_str())
    }

    /// The synced file paths, sorted.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    pub fn extensions(&self) -> &[String] {
        &self.extensions
    }

    /// When the payload was saved, as text for the rollback prompt: `None` unless it is
    /// printable ASCII (see [`printable_ascii`]). `validate` already holds it to the date form.
    pub fn written_at_text(&self) -> Option<String> {
        printable_ascii(&self.written_at)
    }
}

/// Most characters of a remote date that may reach UI text.
const MAX_DATE_CHARS: usize = 32;

/// `text` when it is 1 to 32 characters, all printable ASCII (0x20 to 0x7E); otherwise `None`, so
/// a control, bidi or other non-ASCII character of a remote string never reaches UI text.
pub(crate) fn printable_ascii(text: &str) -> Option<String> {
    let ok = (1..=MAX_DATE_CHARS).contains(&text.len())
        && text.bytes().all(|b| matches!(b, b' '..=b'~'));
    ok.then(|| text.to_string())
}

/// Every check on a payload's parts, in order: counts, fields, then per file path, duplicate,
/// size and hash. A path is checked before it can appear in an error.
fn validate(
    written_at: String,
    machine: String,
    files: Vec<(String, String, String)>,
    extensions: Vec<String>,
) -> Result<Payload, PayloadError> {
    if files.len() > MAX_FILES {
        return Err(PayloadError::TooManyFiles);
    }
    if !is_written_at(&written_at) {
        return Err(PayloadError::BadField("written_at"));
    }
    if !is_machine(&machine) {
        return Err(PayloadError::BadField("machine"));
    }
    if check_extension_ids(&extensions).is_err() || has_repeat(&extensions) {
        return Err(PayloadError::BadExtensions);
    }
    let mut seen = HashSet::new();
    let mut by_path = BTreeMap::new();
    for (path, sha256, text) in files {
        check_path(&path).map_err(|_| PayloadError::BadPath)?;
        // Paths are ASCII (`check_path`), so this folds every case difference.
        if !seen.insert(path.to_ascii_lowercase()) {
            return Err(PayloadError::DuplicatePath);
        }
        if text.len() > MAX_FILE_BYTES {
            return Err(PayloadError::FileTooLarge(path));
        }
        if sha256 != sha256_hex(&text) {
            return Err(PayloadError::ShaMismatch(path));
        }
        by_path.insert(path, FileEntry { sha256, text });
    }
    Ok(Payload {
        written_at,
        machine,
        files: by_path,
        extensions,
    })
}

fn has_repeat(ids: &[String]) -> bool {
    let mut seen = HashSet::new();
    !ids.iter().all(|id| seen.insert(id.as_str()))
}

/// The `written_at` text for a payload made at `now`, in the form `parse_payload` accepts.
pub fn written_at(now: DateTime<Utc>) -> String {
    now.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Exactly `YYYY-MM-DDTHH:MM:SSZ` with a real calendar date and clock time.
fn is_written_at(text: &str) -> bool {
    let bytes = text.as_bytes();
    let separators = [
        (4, b'-'),
        (7, b'-'),
        (10, b'T'),
        (13, b':'),
        (16, b':'),
        (19, b'Z'),
    ];
    if bytes.len() != WRITTEN_AT_LEN
        || !separators
            .iter()
            .all(|&(at, sep)| bytes.get(at) == Some(&sep))
    {
        return false;
    }
    let number = |range: std::ops::Range<usize>| -> Option<u32> {
        let digits = bytes.get(range)?;
        digits
            .iter()
            .all(u8::is_ascii_digit)
            .then(|| digits.iter().fold(0, |n, d| n * 10 + u32::from(d - b'0')))
    };
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        number(0..4),
        number(5..7),
        number(8..10),
        number(11..13),
        number(14..16),
        number(17..19),
    ) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day) && hour < 24 && minute < 60 && second < 60
}

/// Exactly 8 lowercase hex characters.
fn is_machine(text: &str) -> bool {
    text.len() == MACHINE_LEN && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
