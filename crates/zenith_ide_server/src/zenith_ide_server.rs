//! IDE server for external agents (plan 06). Chunk 06.3a: loopback WebSocket listener behind a
//! handshake gate, a JSON-RPC core that relays tool calls and pushed notifications to the
//! workspace, and the per-workspace lifecycle.

pub mod consent;
pub mod lockfile;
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
pub mod ws;

use gpui::App;
use settings::{RegisterSetting, Settings, SettingsContent};

#[derive(Clone, Copy, Debug, PartialEq, Eq, RegisterSetting)]
pub struct IdeServerSettings {
    pub enabled: bool,
    pub port: u16,
    pub claude_code_lockfile: bool,
}

impl Settings for IdeServerSettings {
    fn from_settings(content: &SettingsContent) -> Self {
        let server = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.ide_server.as_ref());
        Self {
            enabled: server.and_then(|s| s.enabled).unwrap_or(false),
            port: server.and_then(|s| s.port).unwrap_or(0),
            claude_code_lockfile: server.and_then(|s| s.claude_code_lockfile).unwrap_or(true),
        }
    }
}

pub fn init(cx: &mut App) {
    IdeServerSettings::register(cx);
    server::init(cx);
}
