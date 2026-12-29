//! Chromium's start-up hook: the extensions it loads.

use cef::rc::Rc;
use cef::*;
use std::path::PathBuf;
use std::sync::OnceLock;

static STRAY_WINDOWS: OnceLock<fn() -> Client> = OnceLock::new();

/// Looks after windows Chromium opens by itself, such as one an extension asked for.
/// Registers with both Misty's standalone `MistyApp` and `tauri-runtime-cef`'s shared
/// `TauriCefBrowserProcessHandler::default_client`.
pub fn watch_stray_windows(client: fn() -> Client) {
    let _ = STRAY_WINDOWS.set(client);
    crate::tauri_runtime::set_default_client_factory(client);
}

wrap_browser_process_handler! {
    struct MistyBrowserProcess {}

    impl BrowserProcessHandler {
        fn default_client(&self) -> Option<Client> {
            STRAY_WINDOWS.get().map(|client| client())
        }

        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            #[cfg(target_os = "macos")]
            crate::macos_app::schedule_pump_work(delay_ms);
            #[cfg(not(target_os = "macos"))]
            let _ = delay_ms;
        }
    }
}

wrap_app! {
    pub struct MistyApp {
        extensions: Vec<PathBuf>,
    }

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(MistyBrowserProcess::new())
        }

        // Never append `disable-features` here. It replaces Chromium's own list, and the sandbox
        // then fails and closes Misty.
        fn on_before_command_line_processing(
            &self,
            process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            let browser_process = process_type.is_none_or(|kind| kind.to_string().is_empty());
            let Some(command_line) = command_line.filter(|_| browser_process) else {
                return;
            };
            // The keychain trusts one exact signature, so every rebuilt copy would ask for the
            // password again. Debug builds stay out of it, as they do for the master key.
            if cfg!(all(debug_assertions, target_os = "macos")) {
                command_line.append_switch(Some(&CefString::from("use-mock-keychain")));
            }
            if self.extensions.is_empty() {
                return;
            }
            let folders = self
                .extensions
                .iter()
                .map(|path| path.to_string_lossy())
                .collect::<Vec<_>>()
                .join(",");
            command_line.append_switch_with_value(
                Some(&CefString::from("load-extension")),
                Some(&CefString::from(folders.as_str())),
            );
        }
    }
}
