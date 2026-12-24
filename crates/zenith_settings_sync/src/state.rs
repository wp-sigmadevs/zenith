//! Local sync state `data_dir()/settings_sync/state.json` (plan UI-56 §4.5, 56.3).
//!
//! It holds the merge bases (stripped text, so no secrets) and the highest generation seen. It
//! never holds a token or a key: there is no field for either, and unknown fields are refused.
use std::{collections::BTreeMap, path::Path};

use ring::digest;
use serde::{Deserialize, Serialize};

use crate::{
    backup::{FsError, PrivateFs},
    envelope::is_valid_sync_id,
    files::{MAX_EXTENSIONS, MAX_FILE_BYTES, MAX_FILES, check_extension_id, check_path},
    github::valid_login,
};

#[cfg(test)]
mod tests;

pub const STATE_FILE: &str = "state.json";
/// 300 files of 256 KiB, plus the JSON around them.
pub const MAX_STATE_BYTES: usize = MAX_FILES * MAX_FILE_BYTES + 1024 * 1024;
/// Ids in `extensions_base`: what this Mac last saw on the list, which is at most the ids
/// installed here plus the ids on the list (200 each).
pub const MAX_EXTENSIONS_BASE: usize = 2 * MAX_EXTENSIONS;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StateError {
    #[error("The sync state file is not valid")]
    Invalid,
    #[error("The sync state file is too large")]
    TooLarge,
    #[error(transparent)]
    Fs(#[from] FsError),
}

/// Gist ids are lowercase hex.
pub(crate) fn is_gist_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Lowercase hex SHA-256 of the text.
pub fn sha256_hex(text: &str) -> String {
    digest::digest(&digest::SHA256, text.as_bytes())
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileBase {
    pub base_sha256: String,
    pub base_text: String,
}

impl FileBase {
    pub fn new(stripped_text: &str) -> Self {
        Self {
            base_sha256: sha256_hex(stripped_text),
            base_text: stripped_text.to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SyncState {
    pub gist_id: Option<String>,
    pub sync_id: Option<String>,
    pub login: Option<String>,
    /// The numeric GitHub user id of the account that created the link; the login is display only.
    pub user_id: Option<u64>,
    pub generation_seen: u64,
    pub files: BTreeMap<String, FileBase>,
    pub extensions_base: Vec<String>,
    pub extensions_ignored: Vec<String>,
}

impl SyncState {
    pub fn to_bytes(&self) -> Result<Vec<u8>, StateError> {
        serde_json::to_vec(self).map_err(|_| StateError::Invalid)
    }

    /// Parses and validates: file keys must be allowlisted paths (the runtime joins them onto
    /// the settings folder) and extension ids must be well formed.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, StateError> {
        if bytes.len() > MAX_STATE_BYTES {
            return Err(StateError::TooLarge);
        }
        let state: Self = serde_json::from_slice(bytes).map_err(|_| StateError::Invalid)?;
        let paths_ok = state.files.keys().all(|path| check_path(path).is_ok());
        let ids_ok = state.extensions_base.len() <= MAX_EXTENSIONS_BASE
            && state.extensions_ignored.len() <= MAX_EXTENSIONS
            && state
                .extensions_base
                .iter()
                .chain(&state.extensions_ignored)
                .all(|id| check_extension_id(id).is_ok());
        // The bases are what a merge trusts: each hash must be the hash of its text.
        let bases_ok = state.files.values().all(|base| {
            base.base_text.len() <= MAX_FILE_BYTES
                && base.base_sha256 == sha256_hex(&base.base_text)
        });
        let names_ok = state.gist_id.as_deref().is_none_or(is_gist_id)
            && state.sync_id.as_deref().is_none_or(is_valid_sync_id)
            && state.login.as_deref().is_none_or(valid_login);
        // A full link names its owner by numeric id: the login can change, the id cannot.
        let owner_ok =
            state.gist_id.is_none() || state.sync_id.is_none() || state.user_id.is_some();
        (paths_ok && ids_ok && bases_ok && names_ok && owner_ok && state.files.len() <= MAX_FILES)
            .then_some(state)
            .ok_or(StateError::Invalid)
    }

    /// Reads `dir/state.json`; `Ok(None)` when there is none yet. A file over `MAX_STATE_BYTES`
    /// is `TooLarge`, and anything `from_bytes` refuses is `Invalid`.
    pub fn load(fs: &dyn PrivateFs, dir: &Path) -> Result<Option<Self>, StateError> {
        match fs.read_private(&dir.join(STATE_FILE), MAX_STATE_BYTES)? {
            None => Ok(None),
            Some(bytes) => Self::from_bytes(&bytes).map(Some),
        }
    }

    /// Writes `dir/state.json` with mode 0600.
    pub fn save(&self, fs: &dyn PrivateFs, dir: &Path) -> Result<(), StateError> {
        fs.create_dir_private(dir)?;
        fs.write_private(&dir.join(STATE_FILE), &self.to_bytes()?)?;
        Ok(())
    }
}
