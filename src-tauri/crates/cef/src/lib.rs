//! Misty's embedded Chromium Embedded Framework (`cef-rs`) Chrome Runtime engine.
//!
//! Provides a single intentional Chromium + CDP browser engine across desktop
//! (macOS, Windows, Linux child views) and headless remote `Bots` (`misty-agents host`),
//! with full MV3 Chrome extension support, Chrome Web Store one-click installs,
//! network-layer `SiteBlocks` + SSRF protection, and a scoped loopback CDP proxy
//! for `browser-use/browser-harness-js`.

pub mod app;
pub mod cdp_proxy;
#[cfg(target_os = "macos")]
pub mod chrome;
pub mod cookies;
mod crx;
pub mod downloads;
pub mod extensions;
pub mod handlers;
pub mod live;
#[cfg(target_os = "macos")]
pub mod macos_app;
pub mod network_guard;
pub mod picker;
pub mod previews;
pub mod profile;
pub mod site_data;
pub mod tab;
pub mod toolbar;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Runtime mode for CEF initialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CefRunMode {
    /// Interactive desktop mode with native child views embedded in Tauri windows.
    DesktopChildView,
    /// Windowless/offscreen headless mode for remote `Bots` (`misty-agents host`).
    HeadlessRemoteBot,
}

/// Configuration for initializing Misty's CEF Chrome Runtime.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CefRuntimeConfig {
    pub mode: CefRunMode,
    /// Root directory for browser profiles (`<data folder>/profiles`).
    pub profiles_root: PathBuf,
    /// Optional local remote-debugging port (0 = disabled, uses in-process CDP).
    pub remote_debugging_port: u16,
    /// Use external message pump (required when sharing main thread with Tauri 2).
    pub external_message_pump: bool,
    /// Optional explicit path to the CEF framework / resources directory.
    pub framework_dir: Option<PathBuf>,
}

impl CefRuntimeConfig {
    pub fn desktop(profiles_root: PathBuf) -> Self {
        Self {
            mode: CefRunMode::DesktopChildView,
            profiles_root,
            remote_debugging_port: 0,
            external_message_pump: true,
            framework_dir: None,
        }
    }

    pub fn headless(profiles_root: PathBuf) -> Self {
        Self {
            mode: CefRunMode::HeadlessRemoteBot,
            profiles_root,
            remote_debugging_port: 0,
            external_message_pump: false,
            framework_dir: None,
        }
    }
}

/// Events emitted by CEF handlers back to Misty's desktop shell or headless host.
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
    FindResult {
        tab_id: String,
        count: i32,
        active_match_ordinal: i32,
        final_update: bool,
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
    BlockedNavigation {
        tab_id: String,
        url: String,
        reason: String,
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
            | Self::FindResult { tab_id, .. }
            | Self::PageFailed { tab_id, .. }
            | Self::PermissionAsked { tab_id, .. }
            | Self::SearchRequested { tab_id, .. }
            | Self::Focused { tab_id }
            | Self::BlockedNavigation { tab_id, .. }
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

/// The browser engine's own form of a Windows window handle.
#[cfg(windows)]
pub fn window_handle(raw: *mut std::ffi::c_void) -> NativeWindowHandle {
    cef::sys::HWND(raw.cast())
}

/// Returns `true` if the current process was launched as a CEF helper subprocess
/// (e.g. `--type=renderer`, `--type=gpu-process`, `--type=utility`).
pub fn is_cef_subprocess_args<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter()
        .any(|arg| arg.as_ref().starts_with("--type="))
}

/// If this process is a CEF subprocess (`--type=...`), execute CEF's subprocess
/// main loop and return `Some(exit_code)`. Otherwise return `None` so Misty's
/// main Tauri application continues booting normally.
///
/// macOS never does this: its child processes are `misty-cef-helper`, which
/// enters Chromium's sandbox first.
#[cfg(not(target_os = "macos"))]
pub fn run_subprocess_if_helper() -> Option<i32> {
    if !is_cef_subprocess_args(std::env::args()) {
        return None;
    }

    let main_args = cef::args::Args::new();
    let mut app: Option<cef::App> = None;
    let code = cef::execute_process(
        Some(main_args.as_main_args()),
        app.as_mut(),
        std::ptr::null_mut(),
    );
    Some(code)
}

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

/// Check if the CEF runtime binary distribution is present on disk and loadable.
#[cfg(target_os = "macos")]
pub fn cef_framework_available(_explicit_dir: Option<&Path>) -> Option<PathBuf> {
    bundled_framework()
}

/// Check if the CEF runtime binary distribution is present on disk and loadable.
#[cfg(not(target_os = "macos"))]
pub fn cef_framework_available(explicit_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = explicit_dir {
        if dir.exists() {
            return Some(dir.to_path_buf());
        }
    }
    if let Ok(env_dir) = std::env::var("CEF_PATH") {
        let path = PathBuf::from(env_dir);
        if path.exists() {
            return Some(path);
        }
    }
    if let Some(dir) = cef::sys::get_cef_dir() {
        if dir.exists() {
            return Some(dir);
        }
    }
    None
}

/// Global CEF runtime handle coordinating profiles, tabs, extensions, downloads,
/// network guards, and the scoped CDP proxy.
pub struct CefBrowserManager {
    config: CefRuntimeConfig,
    initialized: Mutex<bool>,
    start_error: Mutex<Option<String>>,
    pub profiles: Arc<profile::ProfileRegistry>,
    pub tabs: Arc<tab::TabRegistry>,
    pub extensions: Arc<extensions::ExtensionManager>,
    pub downloads: Arc<downloads::DownloadManager>,
    pub network_guard: Arc<network_guard::NetworkGuard>,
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
    pub fn new(config: CefRuntimeConfig) -> Self {
        let profiles = Arc::new(profile::ProfileRegistry::new(config.profiles_root.clone()));
        let tabs = Arc::new(tab::TabRegistry::new());
        let extensions = Arc::new(extensions::ExtensionManager::new(
            config.profiles_root.clone(),
        ));
        let downloads = Arc::new(downloads::DownloadManager::kept_at(
            config.profiles_root.join("downloads.json"),
        ));
        let network_guard = Arc::new(network_guard::NetworkGuard::default());
        let cdp_proxy = Arc::new(cdp_proxy::ScopedCdpProxy::new(
            tabs.clone(),
            network_guard.clone(),
        ));
        Self {
            config,
            initialized: Mutex::new(false),
            start_error: Mutex::new(None),
            profiles,
            tabs,
            extensions,
            downloads,
            network_guard,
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

    pub fn config(&self) -> &CefRuntimeConfig {
        &self.config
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

    /// Initialize CEF Chrome Runtime on the main UI thread.
    ///
    /// Safe to call multiple times (idempotent). Returns `Ok(true)` if CEF
    /// native Chromium initialized, or `Ok(false)` if CEF framework binaries
    /// have not been bundled yet (e.g. unit-test environments without CEF).
    ///
    /// On macOS, call it before the app's run loop is entered. Chromium watches that loop
    /// from here on, and leaving one it never saw entered ends the process.
    pub fn initialize_cef(&self) -> Result<bool, String> {
        let started = self.initialize(false);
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
            .config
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
        self.initialize(true)
    }

    fn initialize(&self, isolated_test: bool) -> Result<bool, String> {
        let mut init = self
            .initialized
            .lock()
            .map_err(|_| "CEF runtime lock poisoned".to_owned())?;
        if *init {
            return Ok(true);
        }

        if cef_framework_available(self.config.framework_dir.as_deref()).is_none() {
            return Ok(false);
        }

        std::fs::create_dir_all(&self.config.profiles_root)
            .map_err(|e| format!("failed to create CEF profiles root: {e}"))?;

        #[cfg(target_os = "macos")]
        {
            helper_beside(&std::env::current_exe().map_err(|error| error.to_string())?)?;
            if !load_bundled_framework() {
                return Ok(false);
            }
            crate::macos_app::ensure_cr_app_protocol();
            crate::chrome::watch_strays();
        }

        let _ = cef::api_hash(cef::sys::CEF_API_VERSION_LAST, 0);

        let root_cache = cef::CefString::from(self.config.profiles_root.to_string_lossy().as_ref());
        #[cfg(target_os = "macos")]
        let dedicated = !isolated_test
            && dedicated_keychain(&self.config.profiles_root)
                .map_err(|e| format!("Cannot determine the Browser Keychain entry: {e}"))?;
        let settings = cef::Settings {
            #[cfg(target_os = "macos")]
            keychain_service_name: if dedicated {
                cef::CefString::from("Misty Browser Safe Storage")
            } else {
                Default::default()
            },
            #[cfg(target_os = "macos")]
            keychain_account_name: if dedicated {
                cef::CefString::from("Misty Browser")
            } else {
                Default::default()
            },
            root_cache_path: root_cache,
            external_message_pump: if self.config.external_message_pump {
                1
            } else {
                0
            },
            windowless_rendering_enabled: if self.config.mode == CefRunMode::HeadlessRemoteBot {
                1
            } else {
                0
            },
            remote_debugging_port: self.config.remote_debugging_port as i32,
            command_line_args_disabled: 1,
            // Windows needs CEF's bootstrap program before its sandbox can run.
            no_sandbox: if cfg!(target_os = "macos") { 0 } else { 1 },
            ..Default::default()
        };

        let main_args = cef::args::Args::new();
        let mut app = Some(app::MistyApp::new(
            self.extensions.take_for_launch(),
            isolated_test,
        ));
        let ok = cef::initialize(
            Some(main_args.as_main_args()),
            Some(&settings),
            app.as_mut(),
            std::ptr::null_mut(),
        );
        if ok != 1 {
            return Err("Chromium could not start.".to_owned());
        }

        *init = true;
        Ok(true)
    }

    /// Pump one slice of the CEF message loop when `external_message_pump` is enabled.
    pub fn pump_message_loop(&self) {
        if self.is_initialized() && self.config.external_message_pump {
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
            #[cfg(target_os = "macos")]
            {
                crate::chrome::adopt_strays(self);
                crate::chrome::hold_popup();
                crate::chrome::finish_switch();
            }
            TURN.with(|turn| turn.borrow_mut().depth -= 1);
        }
    }

    pub fn is_initialized(&self) -> bool {
        self.initialized.lock().map(|g| *g).unwrap_or(false)
    }

    /// Cleanly shut down CEF on application exit.
    pub fn shutdown(&self) {
        // Chromium crashes if it is shut down around a page that is still open.
        #[cfg(target_os = "macos")]
        if self.is_initialized() && !crate::chrome::close_all() {
            return;
        }
        self.tabs.close_all();
        // Shutdown can run nested AppKit events, including the CEF pump
        // timer. Stop pumping and release the lock before entering CEF.
        let running = self
            .initialized
            .lock()
            .is_ok_and(|mut init| std::mem::take(&mut *init));
        if running {
            cef::shutdown();
        }
    }
}

// Changing OSCrypt's service on an existing root loses access to encrypted
// cookies. Record the choice before Chromium writes anything on first launch.
#[cfg(target_os = "macos")]
fn dedicated_keychain(root: &Path) -> std::io::Result<bool> {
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
