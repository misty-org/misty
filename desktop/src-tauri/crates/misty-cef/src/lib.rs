//! Misty's embedded Chromium Embedded Framework (`cef-rs`) Chrome Runtime engine.
//!
//! Provides a single intentional Chromium + CDP browser engine across desktop
//! (macOS, Windows, Linux child views) and headless remote `Bots` (`misty-agents host`),
//! with full MV3 Chrome extension support, Chrome Web Store one-click installs,
//! network-layer `SiteBlocks` + SSRF protection, and a scoped loopback CDP proxy
//! for `browser-use/browser-harness-js`.

pub mod tauri_runtime;
pub use tauri_runtime::*;

pub mod app;
#[cfg(target_os = "macos")]
mod app_copies;
pub mod bot_click_lock;
pub mod bot_network_lock;
mod bot_network_rules;
pub mod bot_profile;
pub mod cdp_proxy;
pub mod chrome;
pub mod cookies;
mod crx;
pub mod downloads;
pub mod extensions;
mod extensions_fs;
pub mod handlers;
mod handlers_ui;
pub mod live;
#[cfg(target_os = "macos")]
pub mod macos_app;
pub mod network_guard;
mod outside_cookies;
pub mod picker;
#[cfg(not(target_os = "macos"))]
pub mod platform_views;
pub mod previews;
pub mod profile;
pub mod site_data;
pub mod tab;
pub mod toolbar;

use serde::{Deserialize, Serialize};
#[cfg(target_os = "macos")]
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

/// Events emitted by CEF handlers back to Misty's desktop shell.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BrowserEngineEvent {
    PageState {
        tab_id: String,
        url: String,
        title: String,
        loading: bool,
        can_go_back: bool,
        can_go_forward: bool,
    },
    TitleChanged {
        tab_id: String,
        title: String,
    },
    FaviconChanged {
        tab_id: String,
        urls: Vec<String>,
    },
    DownloadUpdated(downloads::DownloadRecord),
    ExtensionChanged {
        profile_id: String,
        extensions: Vec<extensions::InstalledExtension>,
    },
    PopupRequested {
        source_tab_id: String,
        target_url: String,
        disposition: String,
    },
    PageFailed {
        tab_id: String,
        url: String,
        offline: bool,
        /// The page's own process ended, so the address is fine and loading again works.
        crashed: bool,
        message: String,
    },
    PermissionAsked {
        tab_id: String,
        ask_id: String,
        origin: String,
        wants: Vec<String>,
    },
    PermissionEnded {
        ask_id: String,
    },
    SearchRequested {
        tab_id: String,
        text: String,
    },
    CopyRequested {
        text: String,
    },
    Focused {
        tab_id: String,
    },
    CdpReady {
        tab_id: String,
        target_id: String,
    },
    DialogHeld {
        tab_id: String,
    },
    WebStoreAction {
        tab_id: String,
        action: String,
        store_id: String,
    },
    /// Chrome brought a tab forward that isn't the open one, as an extension may ask.
    Activated {
        tab_id: String,
    },
    /// What the page's own media session reports, as the page-media script sent it.
    PageMedia {
        tab_id: String,
        raw: String,
    },
    Closed {
        tab_id: String,
        /// The page or an extension closed it, not Misty.
        by_itself: bool,
    },
}

impl BrowserEngineEvent {
    /// The tab this is about, when it is about one.
    pub fn tab_id(&self) -> Option<&str> {
        match self {
            Self::PageState { tab_id, .. }
            | Self::TitleChanged { tab_id, .. }
            | Self::FaviconChanged { tab_id, .. }
            | Self::PageFailed { tab_id, .. }
            | Self::PermissionAsked { tab_id, .. }
            | Self::SearchRequested { tab_id, .. }
            | Self::Focused { tab_id }
            | Self::CdpReady { tab_id, .. }
            | Self::DialogHeld { tab_id }
            | Self::WebStoreAction { tab_id, .. }
            | Self::Activated { tab_id }
            | Self::PageMedia { tab_id, .. }
            | Self::Closed { tab_id, .. } => Some(tab_id),
            Self::PopupRequested { source_tab_id, .. } => Some(source_tab_id),
            Self::DownloadUpdated(record) => Some(&record.tab_id),
            Self::ExtensionChanged { .. }
            | Self::PermissionEnded { .. }
            | Self::CopyRequested { .. } => None,
        }
    }
}

pub type EventSink = Arc<dyn Fn(BrowserEngineEvent) + Send + Sync>;

/// One key pressed while a page has focus, before the page sees it.
#[derive(Debug, Clone)]
pub struct KeyPress {
    pub tab_id: String,
    pub windows_key_code: i32,
    pub character: Option<char>,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
    pub repeat: bool,
    pub editable: bool,
}

/// Returns `true` when Misty took the key, so the page never gets it.
pub type KeySink = Arc<dyn Fn(KeyPress) -> bool + Send + Sync>;
pub type NativeWindowHandle = cef::sys::cef_window_handle_t;

/// Legacy fallback error string if Chromium could not start on this system.
pub const UNAVAILABLE: &str = "The Browser is currently unavailable on this system.";

/// The framework inside this app's own bundle. Child processes run in
/// Chromium's sandbox, which can read only what the bundle holds.
#[cfg(target_os = "macos")]
fn bundled_framework() -> Option<PathBuf> {
    let framework = std::env::current_exe()
        .ok()?
        .parent()?
        .join("../Frameworks/Chromium Embedded Framework.framework");
    framework.exists().then_some(framework)
}

/// Chromium looks for its helper by this program's name, and ends the whole app
/// when the helper isn't there. Check first, so Misty can say so instead.
#[cfg(target_os = "macos")]
fn helper_beside(program: &Path) -> Result<(), String> {
    let name = program
        .file_name()
        .map(|name| format!("{} Helper", name.to_string_lossy()))
        .unwrap_or_default();
    let found = program.parent().is_some_and(|folder| {
        folder
            .join(format!("../Frameworks/{name}.app/Contents/MacOS/{name}"))
            .is_file()
    });
    if found {
        Ok(())
    } else {
        Err(format!(
            "Chromium's helper `{name}` is missing from this app."
        ))
    }
}

#[cfg(target_os = "macos")]
fn load_bundled_framework() -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    bundled_framework()
        .and_then(|path| path.join("Chromium Embedded Framework").canonicalize().ok())
        .and_then(|path| CString::new(path.as_os_str().as_bytes()).ok())
        .is_some_and(|path| unsafe { cef::sys::cef_load_library(path.as_ptr().cast()) == 1 })
}

/// Global CEF runtime handle coordinating profiles, tabs, extensions, downloads,
/// network guards, and the scoped CDP proxy.
pub struct CefBrowserManager {
    /// Root folder for browser profiles (`<data folder>/profiles`).
    profiles_root: PathBuf,
    initialized: Mutex<bool>,
    /// `true` only when `CefBrowserManager::initialize_cef()` initialized CEF itself
    /// (standalone examples). When attached to `tauri-runtime-cef`, `false` so CEF
    /// shutdown stays exclusively owned by `tauri-runtime-cef`.
    owns_cef: Mutex<bool>,
    start_error: Mutex<Option<String>>,
    pub profiles: Arc<profile::ProfileRegistry>,
    pub tabs: Arc<tab::TabRegistry>,
    pub extensions: Arc<extensions::ExtensionManager>,
    pub downloads: Arc<downloads::DownloadManager>,
    pub network_guard: Arc<network_guard::NetworkGuard>,
    pub bot_network_lock: Arc<bot_network_lock::BotNetworkLockRegistry>,
    pub bot_click_lock: Arc<bot_click_lock::BotClickLock>,
    pub cdp_proxy: Arc<cdp_proxy::ScopedCdpProxy>,
    event_sink: Mutex<Option<EventSink>>,
    key_sink: Mutex<Option<KeySink>>,
}

/// Whether the main thread is inside Chromium's turn, and what is waiting for the next one.
#[derive(Default)]
struct Turn {
    pumped: bool,
    depth: u32,
    waiting: Vec<BrowserEngineEvent>,
}

thread_local! {
    static TURN: std::cell::RefCell<Turn> = std::cell::RefCell::new(Turn::default());
}

static GLOBAL_MANAGER: OnceLock<Arc<CefBrowserManager>> = OnceLock::new();

impl CefBrowserManager {
    pub fn new(profiles_root: PathBuf) -> Self {
        let profiles = Arc::new(profile::ProfileRegistry::new(profiles_root.clone()));
        let tabs = Arc::new(tab::TabRegistry::new());
        let extensions = Arc::new(extensions::ExtensionManager::new(profiles_root.clone()));
        let downloads = Arc::new(downloads::DownloadManager::kept_at(
            profiles_root.join("downloads.json"),
        ));
        let network_guard = Arc::new(network_guard::NetworkGuard::default());
        let bot_network_lock = Arc::new(bot_network_lock::BotNetworkLockRegistry::default());
        let bot_click_lock = Arc::new(bot_click_lock::BotClickLock);
        let cdp_proxy = Arc::new(cdp_proxy::ScopedCdpProxy::with_bot_locks(
            tabs.clone(),
            network_guard.clone(),
            bot_network_lock.clone(),
            bot_click_lock.clone(),
        ));
        Self {
            profiles_root,
            initialized: Mutex::new(false),
            owns_cef: Mutex::new(false),
            start_error: Mutex::new(None),
            profiles,
            tabs,
            extensions,
            downloads,
            network_guard,
            bot_network_lock,
            bot_click_lock,
            cdp_proxy,
            event_sink: Mutex::new(None),
            key_sink: Mutex::new(None),
        }
    }

    pub fn install_global(manager: Arc<Self>) -> Arc<Self> {
        GLOBAL_MANAGER.get_or_init(|| manager.clone());
        manager
    }

    pub fn global() -> Option<Arc<Self>> {
        GLOBAL_MANAGER.get().cloned()
    }

    pub fn set_event_sink(&self, sink: EventSink) {
        if let Ok(mut slot) = self.event_sink.lock() {
            *slot = Some(sink);
        }
    }

    pub fn set_key_sink(&self, sink: KeySink) {
        if let Ok(mut slot) = self.key_sink.lock() {
            *slot = Some(sink);
        }
    }

    pub fn take_key(&self, key: KeyPress) -> bool {
        let sink = self.key_sink.lock().ok().and_then(|slot| slot.clone());
        sink.is_some_and(|sink| sink(key))
    }

    /// Evaluates a Bot UI interaction against `BotClickLock` and the tab's active
    /// `BotNetworkLockRegistry` policy before dispatching to Chromium.
    pub fn check_bot_click(
        &self,
        tab_id: &str,
        page_url: &str,
        target: &bot_click_lock::ClickTarget,
    ) -> bot_click_lock::ClickLockDecision {
        self.bot_click_lock
            .evaluate_and_record(&self.bot_network_lock, tab_id, page_url, target)
    }

    /// Tells Misty what happened. AppKit also calls Chromium in the middle of Misty's own work,
    /// such as while a window closes, and listening then would crash it. Those wait for
    /// Chromium's next turn.
    pub fn emit(&self, event: BrowserEngineEvent) {
        let event = TURN.with(|turn| {
            let mut turn = turn.borrow_mut();
            if turn.pumped && turn.depth == 0 {
                turn.waiting.push(event);
                None
            } else {
                Some(event)
            }
        });
        if let Some(event) = event {
            self.deliver(event);
        }
    }

    fn deliver(&self, event: BrowserEngineEvent) {
        let sink = self.event_sink.lock().ok().and_then(|slot| slot.clone());
        if let Some(sink) = sink {
            sink(event);
        }
    }

    /// Runs pre-initialization housekeeping before `tauri-runtime-cef` calls `cef::initialize()`.
    /// Cleans up stale macOS app clones and registers the stray-window `default_client` factory
    /// so windows opened by Chrome extensions are adopted as Misty tabs from startup.
    pub fn prepare_for_runtime() {
        #[cfg(target_os = "macos")]
        crate::app_copies::remove_stale();
        crate::chrome::watch_strays();
    }

    /// Attaches Misty's browser manager to the single process-wide CEF runtime already
    /// initialized by `tauri-runtime-cef`. Installs the post-pump hook so deferred events,
    /// stray-window adoption, popup anchoring, and tab switches run after every CEF pump slice.
    pub fn attach_to_runtime(&self) -> Result<bool, String> {
        let mut init = self
            .initialized
            .lock()
            .map_err(|_| "CEF runtime lock poisoned".to_owned())?;
        if *init {
            return Ok(true);
        }
        std::fs::create_dir_all(&self.profiles_root)
            .map_err(|e| format!("failed to create CEF profiles root: {e}"))?;
        crate::chrome::watch_strays();
        crate::tauri_runtime::set_post_pump_hook(post_pump_hook);
        if let Ok(mut owns) = self.owns_cef.lock() {
            *owns = false;
        }
        *init = true;
        Ok(true)
    }

    /// Runs deferred browser-manager work immediately after a CEF message-loop slice pumped by
    /// `tauri-runtime-cef`.
    pub(crate) fn on_after_pump(&self) {
        if !self.is_initialized() {
            return;
        }
        let waiting = TURN.with(|turn| {
            let mut turn = turn.borrow_mut();
            turn.pumped = true;
            turn.depth += 1;
            std::mem::take(&mut turn.waiting)
        });
        for event in waiting {
            self.deliver(event);
        }
        crate::chrome::adopt_strays(self);
        crate::chrome::hold_popup();
        crate::chrome::finish_switch();
        #[cfg(target_os = "macos")]
        {
            crate::chrome::return_to_misty_on_leave();
            crate::macos_app::return_to_misty_from_embedded();
        }
        TURN.with(|turn| turn.borrow_mut().depth -= 1);
    }

    /// Initialize CEF Chrome Runtime on the main UI thread (standalone examples only).
    ///
    /// Safe to call multiple times (idempotent). Returns `Ok(true)` if CEF
    /// native Chromium initialized, or `Ok(false)` if CEF framework binaries
    /// have not been bundled yet (e.g. unit-test environments without CEF).
    ///
    /// On macOS, call it before the app's run loop is entered. Chromium watches that loop
    /// from here on, and leaving one it never saw entered ends the process.
    pub fn initialize_cef(&self) -> Result<bool, String> {
        let started = self.initialize();
        if let (Err(error), Ok(mut slot)) = (&started, self.start_error.lock()) {
            *slot = Some(error.clone());
        }
        started
    }

    /// Why Chromium could not start, if it was tried and failed.
    pub fn start_error(&self) -> Option<String> {
        self.start_error.lock().ok().and_then(|slot| slot.clone())
    }

    /// Only the standalone smoke example uses this, with a disposable profile.
    #[cfg(all(debug_assertions, target_os = "macos"))]
    pub fn initialize_smoke_test(&self) -> Result<bool, String> {
        let parent = std::env::temp_dir()
            .canonicalize()
            .map_err(|e| e.to_string())?;
        let root = self
            .profiles_root
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if root.parent() != Some(parent.as_path())
            || !root
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("misty-cef-test-"))
        {
            return Err("A disposable smoke profile is required.".into());
        }
        self.initialize()
    }

    #[cfg(not(target_os = "macos"))]
    fn initialize(&self) -> Result<bool, String> {
        Err(UNAVAILABLE.to_owned())
    }

    #[cfg(target_os = "macos")]
    fn initialize(&self) -> Result<bool, String> {
        let mut init = self
            .initialized
            .lock()
            .map_err(|_| "CEF runtime lock poisoned".to_owned())?;
        if *init {
            return Ok(true);
        }

        if bundled_framework().is_none() {
            return Ok(false);
        }

        std::fs::create_dir_all(&self.profiles_root)
            .map_err(|e| format!("failed to create CEF profiles root: {e}"))?;

        helper_beside(&std::env::current_exe().map_err(|error| error.to_string())?)?;
        if !load_bundled_framework() {
            return Ok(false);
        }
        crate::app_copies::remove_stale();
        crate::macos_app::ensure_cr_app_protocol();
        crate::chrome::watch_strays();

        let _ = cef::api_hash(cef::sys::CEF_API_VERSION_LAST, 0);

        let root_cache = cef::CefString::from(self.profiles_root.to_string_lossy().as_ref());
        let dedicated = !cfg!(debug_assertions)
            && dedicated_keychain(&self.profiles_root)
                .map_err(|e| format!("Cannot determine the Browser Keychain entry: {e}"))?;
        let settings = cef::Settings {
            keychain_service_name: if dedicated {
                cef::CefString::from("Misty Browser Safe Storage")
            } else {
                Default::default()
            },
            keychain_account_name: if dedicated {
                cef::CefString::from("Misty Browser")
            } else {
                Default::default()
            },
            root_cache_path: root_cache,
            external_message_pump: 1,
            command_line_args_disabled: 1,
            no_sandbox: 0,
            ..Default::default()
        };

        let main_args = cef::args::Args::new();
        let mut app = Some(app::MistyApp::new(self.extensions.take_for_launch()));
        let ok = cef::initialize(
            Some(main_args.as_main_args()),
            Some(&settings),
            app.as_mut(),
            std::ptr::null_mut(),
        );
        if ok != 1 {
            return Err("Chromium could not start.".to_owned());
        }

        if let Ok(mut owns) = self.owns_cef.lock() {
            *owns = true;
        }
        *init = true;
        Ok(true)
    }

    /// Pump one slice of the CEF message loop when `external_message_pump` is enabled.
    #[cfg(target_os = "macos")]
    pub fn pump_message_loop(&self) {
        if self.is_initialized() {
            let waiting = TURN.with(|turn| {
                let mut turn = turn.borrow_mut();
                turn.pumped = true;
                turn.depth += 1;
                std::mem::take(&mut turn.waiting)
            });
            for event in waiting {
                self.deliver(event);
            }
            cef::do_message_loop_work();
            crate::chrome::adopt_strays(self);
            crate::chrome::hold_popup();
            crate::chrome::finish_switch();
            TURN.with(|turn| turn.borrow_mut().depth -= 1);
        }
    }

    pub fn is_initialized(&self) -> bool {
        self.initialized.lock().map(|g| *g).unwrap_or(false)
    }

    /// Cleanly shut down CEF on application exit.
    pub fn shutdown(&self) {
        // Chromium crashes if it is shut down around a page that is still open.
        if self.is_initialized() && !crate::chrome::close_all() {
            return;
        }
        self.tabs.close_all();
        // Shutdown can run nested AppKit/UI events. Stop pumping and release the lock before
        // entering CEF. When attached to `tauri-runtime-cef`, `owns_cef` is `false` so
        // `tauri-runtime-cef` performs the single process-wide `cef::shutdown()`.
        let running = self
            .initialized
            .lock()
            .is_ok_and(|mut init| std::mem::take(&mut *init));
        let owns = self
            .owns_cef
            .lock()
            .is_ok_and(|mut owns| std::mem::take(&mut *owns));
        if running && owns {
            cef::shutdown();
        }
    }
}

fn post_pump_hook() {
    if let Some(manager) = CefBrowserManager::global() {
        manager.on_after_pump();
    }
}

// Changing OSCrypt's service on an existing root loses access to encrypted
// cookies. Record the choice before Chromium writes anything on first launch.
#[cfg(target_os = "macos")]
pub fn dedicated_keychain(root: &Path) -> std::io::Result<bool> {
    let marker = root.join(".misty-browser-keychain-v1");
    if marker.try_exists()? {
        return Ok(true);
    }
    if std::fs::read_dir(root)?.next().transpose()?.is_some() {
        return marker.try_exists();
    }
    match std::fs::File::create_new(marker) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(true),
        Err(e) => Err(e),
    }
}

#[cfg(all(test, target_os = "macos"))]
mod helper_tests {
    use super::helper_beside;

    #[test]
    fn keychain_choice_survives_restarts_and_preserves_existing_profiles() {
        let fresh = tempfile::tempdir().unwrap();
        assert!(super::dedicated_keychain(fresh.path()).unwrap());
        std::fs::create_dir(fresh.path().join("Default")).unwrap();
        assert!(super::dedicated_keychain(fresh.path()).unwrap());
        let legacy = tempfile::tempdir().unwrap();
        std::fs::create_dir(legacy.path().join("Default")).unwrap();
        assert!(!super::dedicated_keychain(legacy.path()).unwrap());
        assert!(!super::dedicated_keychain(legacy.path()).unwrap());
    }

    #[test]
    fn the_helper_is_named_after_the_program_not_the_app() {
        let app = tempfile::tempdir().unwrap();
        let contents = app.path().join("Misty.app/Contents");
        let program = contents.join("MacOS/misty-desktop");
        std::fs::create_dir_all(contents.join("MacOS")).unwrap();
        let add = |name: &str| {
            let folder = contents.join(format!("Frameworks/{name}.app/Contents/MacOS"));
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(name), "").unwrap();
        };
        add("Misty Helper");
        assert!(helper_beside(&program).is_err());
        add("misty-desktop Helper");
        assert!(helper_beside(&program).is_ok());
    }
}
