//! IDE server for external agents (plan 06). Chunk 06.3a: loopback WebSocket listener behind a
//! handshake gate, a JSON-RPC core that relays tool calls and pushed notifications to the
//! workspace, and the per-workspace lifecycle.

pub mod consent;
mod consent_modal;
#[cfg(test)]
mod consent_tests;
mod diagnostics;
#[cfg(test)]
mod diagnostics_tests;
pub mod http;
#[cfg(test)]
mod http_serve_tests;
#[cfg(test)]
mod http_server_tests;
#[cfg(test)]
mod http_tests;
pub mod lockfile;
mod mention;
#[cfg(test)]
mod mention_tests;
mod open_diff;
#[cfg(test)]
mod open_diff_tests;
mod open_file;
#[cfg(test)]
mod open_file_tests;
pub mod paths_guard;
pub mod rpc;
mod selection;
#[cfg(test)]
mod selection_tests;
pub mod server;
pub mod status;
#[cfg(test)]
mod status_tests;
#[cfg(test)]
mod tests;
pub mod token;
pub mod tools;
mod waits;
#[cfg(test)]
mod waits_tests;
pub mod ws;
#[cfg(test)]
mod ws_calls_tests;

use gpui::{App, actions};
use settings::{RegisterSetting, Settings, SettingsContent};
use std::path::{Path, PathBuf};

actions!(
    zenith_ide_server,
    [
        /// Opens the question about a program that wants to connect to the IDE server.
        ApproveConnection,
        /// Forgets every "Always allow" answer and disconnects the programs that were allowed.
        ForgetConnectionApprovals,
        /// Sends the selection (file and lines) to Claude Code as an at-mention.
        SendToClaudeCode
    ]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, RegisterSetting)]
pub struct IdeServerSettings {
    pub enabled: bool,
    pub port: u16,
    pub claude_code_lockfile: bool,
    pub mcp_http: bool,
}

impl Settings for IdeServerSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let server = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.ide_server.as_ref());
        Self {
            enabled: server.and_then(|s| s.enabled).unwrap_or(true),
            port: server.and_then(|s| s.port).unwrap_or(0),
            claude_code_lockfile: server.and_then(|s| s.claude_code_lockfile).unwrap_or(true),
            mcp_http: server.and_then(|s| s.mcp_http).unwrap_or(false),
        }
    }
}

/// The folder of scratch files, the one place outside the project whose files a selection is
/// reported from. The same setting and default as `zenith_scratches::store_dir`, read here so that
/// this crate does not depend on that optional one.
#[derive(Clone, Debug, PartialEq, Eq, RegisterSetting)]
pub struct ScratchFolder {
    pub path: PathBuf,
}

impl Settings for ScratchFolder {
    fn from_settings(content: &SettingsContent) -> Self {
        let path = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.scratches.as_ref())
            .and_then(|scratches| scratches.directory.as_deref())
            .map(Path::new)
            .filter(|folder| folder.is_absolute())
            .map_or_else(|| paths::data_dir().join("scratches"), Path::to_path_buf);
        Self { path }
    }
}

pub fn init(cx: &mut App) {
    IdeServerSettings::register(cx);
    ScratchFolder::register(cx);
    server::init(cx);
}
