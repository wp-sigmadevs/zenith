//! IDE server for external agents (plan 06). Chunk 06.2: loopback WebSocket listener behind a
//! handshake gate, a JSON-RPC core with no tools yet, and the per-workspace lifecycle.

pub mod lockfile;
pub mod rpc;
pub mod server;
#[cfg(test)]
mod tests;
pub mod token;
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
