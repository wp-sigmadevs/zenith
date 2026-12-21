//! Settings sync through an encrypted GitHub gist (plan UI-56).
//!
//! 56.1 is the pure core: the passphrase key, the AEAD envelope and its parser. 56.2 decides
//! what may leave the machine (strip, secret scan, path rules) and which pulled values need a
//! confirm prompt. 56.4 adds `github`, the only module that touches the network. 56.5c adds the
//! local disk (`local_files` reads, `apply` backs up and writes, `private_fs` is the real file
//! system); 56.5c-2 adds `run`, one sync run over all of them; 56.5d adds `triggers`, what starts
//! one; 56.5e-1 adds `status_item`, the status-bar icon and the `SyncNow` action, and `init`, the
//! one call the app makes; 56.5e-2 adds `toasts`; 56.6a adds `dialog`, the Settings Sync modal that
//! the `Open` action and the icon show. The rest touches neither the network, the disk nor the UI.

mod apply;
mod backup;
mod classify;
pub mod device_flow;
mod dialog;
mod engine;
mod envelope;
mod extensions;
mod files;
pub mod gist;
pub mod github;
mod jsonc;
pub mod keychain;
mod local_files;
mod merge;
mod payload;
mod private_fs;
mod rekey;
mod run;
mod runtime;
mod secret_name;
mod setup;
mod shrink;
mod state;
mod status;
mod status_item;
mod strip;
mod sync_settings;
#[cfg(test)]
mod test_support;
mod toasts;
mod triggers;
mod validators;
mod value_scan;

pub use apply::*;
pub use backup::*;
pub use classify::*;
pub use engine::*;
pub use envelope::*;
pub use files::*;
pub use local_files::*;
pub use merge::Side;
pub use payload::*;
pub use private_fs::*;
pub use run::{Carry, ConflictId, OpenConflict, RunReport};
pub use runtime::*;
pub use secret_name::is_secret_name;
pub use setup::{Setup, SetupError, SignInFailure};
pub use shrink::Shrink;
pub use state::*;
pub use status::*;
pub use status_item::{ChangePassphrase, Open, SyncNow, SyncStatusItem, title_look};
pub use strip::*;
pub use sync_settings::*;
pub use validators::*;
pub use value_scan::*;

/// Starts the session and adds the status-bar icon. Called once from `zenith::init`, which runs
/// after the file system and the HTTP client are set up. Does nothing on a second call, and
/// logs and does nothing if the state folder path is unusable.
pub fn init(cx: &mut gpui::App) {
    if cx.has_global::<GlobalSettingsSync>() {
        return;
    }
    let deps = match Deps::system(cx) {
        Ok(deps) => deps,
        Err(error) => {
            log::error!("settings sync is off: its state folder is unusable ({error:?})");
            return;
        }
    };
    init_with(deps, cx);
    toasts::init(cx);
    status_item::init(cx);
}
