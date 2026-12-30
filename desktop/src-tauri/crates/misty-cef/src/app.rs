//! Chromium's start-up hook: the client for windows it opens by itself.

use cef::Client;

/// Looks after windows Chromium opens by itself, such as one an extension asked for.
/// Registers with `tauri-runtime-cef`'s shared `TauriCefBrowserProcessHandler::default_client`.
pub fn watch_stray_windows(client: fn() -> Client) {
    crate::tauri_runtime::set_default_client_factory(client);
}
