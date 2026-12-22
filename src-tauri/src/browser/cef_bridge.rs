//! Bridge between Tauri's desktop `Window` / `AppHandle` and `misty-cef`'s live
//! Chromium Embedded Framework child views on the platform main UI thread.

use misty_cef::tab::{TabBounds, TabCreateSpec};
use misty_cef::CefBrowserManager;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use tauri::{AppHandle, Manager, Window};

/// Extract the native parent view handle (`NSView*` on macOS, `HWND` on Windows)
/// from a Tauri `Window` on the main thread.
#[cfg(target_os = "macos")]
fn native_parent_handle(window: &Window) -> Result<misty_cef::NativeWindowHandle, String> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    let ns_win = window.ns_window().map_err(|e| e.to_string())?;
    if ns_win.is_null() {
        return Err("Tauri window has no NSWindow handle.".to_owned());
    }
    let content_view: *mut AnyObject =
        unsafe { msg_send![ns_win.cast::<AnyObject>(), contentView] };
    if content_view.is_null() {
        return Err("Tauri NSWindow has no contentView.".to_owned());
    }
    Ok(content_view.cast())
}

#[cfg(target_os = "windows")]
fn native_parent_handle(window: &Window) -> Result<misty_cef::NativeWindowHandle, String> {
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    Ok(misty_cef::window_handle(hwnd.0))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn native_parent_handle(_window: &Window) -> Result<misty_cef::NativeWindowHandle, String> {
    Ok(0)
}

/// Start Chromium. Call once, on the main thread, before the app's event loop runs.
/// Chromium counts each time that loop is entered and left, so starting it from inside
/// the loop leaves the count one short and Chromium ends the whole app.
pub fn start(app: &AppHandle) {
    let profiles_root = ::files::paths::misty_home_dir().map_or_else(
        || std::env::temp_dir().join("profiles"),
        |home| storage::browser_profiles::open(&home),
    );
    let manager = Arc::new(CefBrowserManager::new(
        misty_cef::CefRuntimeConfig::desktop(profiles_root),
    ));
    CefBrowserManager::install_global(manager.clone());
    misty_cef::live::set_media_script(misty_page_runtime::browser::PAGE_MEDIA);
    crate::browser::cef_commands::attach_tauri_event_sink(app.clone(), &manager);
    attach_shortcuts(app.clone(), &manager);
    match manager.initialize_cef() {
        Ok(true) => start_message_loop_pump(app.clone(), manager.clone()),
        Ok(false) => {}
        Err(error) => eprintln!("Web pages are unavailable: {error}"),
    }
    let services = manager.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = services.cdp_proxy.start().await {
            eprintln!("Misty CEF Scoped CDP proxy failed to start: {err}");
        }
    });
    app.manage(manager);
}

/// Give Chromium time on the main thread, about 60 times a second.
#[cfg(target_os = "macos")]
fn start_message_loop_pump(_app: AppHandle, _manager: Arc<CefBrowserManager>) {
    misty_cef::macos_app::start_pump_timer();
}

#[cfg(not(target_os = "macos"))]
fn start_message_loop_pump(app: AppHandle, manager: Arc<CefBrowserManager>) {
    std::thread::Builder::new()
        .name("misty-cef-pump".into())
        .spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(16));
            if manager.is_initialized() {
                let mgr = manager.clone();
                let _ = app.run_on_main_thread(move || {
                    mgr.pump_message_loop();
                });
            }
        })
        .ok();
}

/// Which Misty window each page belongs to, and how often each window has started over. Pages live
/// outside Misty's own view, so nothing else ends them when it reloads or closes.
#[derive(Default)]
struct Owners {
    pages: HashMap<String, String>,
    starts: HashMap<String, u64>,
}

static OWNERS: LazyLock<Mutex<Owners>> = LazyLock::new(Mutex::default);

/// Compare this before and after opening a page: if it changed, what asked for the page is gone.
pub fn window_start(window: &str) -> u64 {
    OWNERS
        .lock()
        .ok()
        .and_then(|owners| owners.starts.get(window).copied())
        .unwrap_or_default()
}

pub fn forget_page(tab_id: &str) {
    if let Ok(mut owners) = OWNERS.lock() {
        owners.pages.remove(tab_id);
    }
}

/// The local previews open in one window, or in all of them. They have no browser session.
pub fn previews_of(window: Option<&str>) -> Vec<String> {
    OWNERS
        .lock()
        .map(|owners| {
            owners
                .pages
                .iter()
                .filter(|(id, owner)| {
                    misty_cef::previews::is(id) && window.is_none_or(|window| *owner == window)
                })
                .map(|(id, _)| id.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// Ends every page a window opened, with the popups and small windows that came from them.
pub fn close_window(app: &AppHandle, window: &str) {
    let Ok(mut owners) = OWNERS.lock() else {
        return;
    };
    *owners.starts.entry(window.to_owned()).or_default() += 1;
    let ids: Vec<String> = owners
        .pages
        .iter()
        .filter(|(_, owner)| *owner == window)
        .map(|(id, _)| id.clone())
        .collect();
    for id in &ids {
        owners.pages.remove(id);
    }
    drop(owners);
    let _ = app.run_on_main_thread(move || {
        for id in &ids {
            let _ = misty_cef::live::close_on_ui_thread(id);
        }
        #[cfg(target_os = "macos")]
        misty_cef::chrome::close_small_windows_on_ui_thread(&ids);
    });
}

/// Create a live CEF Chrome-runtime child view inside `window`.
/// Returns `Ok(true)` if CEF created the Chromium view, or `Err` if CEF could not boot.
pub async fn create_tab(
    app: &AppHandle,
    window: Window,
    spec: TabCreateSpec,
) -> Result<bool, String> {
    let manager = app
        .try_state::<Arc<CefBrowserManager>>()
        .ok_or_else(|| "CEF browser manager is not registered.".to_owned())?
        .inner()
        .clone();
    let downloads_dir = downloads_dir();

    if let Ok(mut owners) = OWNERS.lock() {
        owners
            .pages
            .insert(spec.id.clone(), window.label().to_owned());
    }
    let tab_id = spec.id.clone();
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let result = (|| {
            let parent = native_parent_handle(&window)?;
            misty_cef::live::create_child_browser_on_ui_thread(manager, parent, spec, downloads_dir)
        })();
        let _ = tx.send(result);
    })
    .map_err(|e| format!("failed to dispatch CEF tab create to main thread: {e}"))?;

    let created = rx
        .await
        .map_err(|_| "CEF tab create channel closed.".to_owned())
        .and_then(|created| created);
    if !matches!(created, Ok(true)) {
        forget_page(&tab_id);
    }
    created
}

pub async fn reconcile_tab(
    app: &AppHandle,
    window: &str,
    tab_id: String,
    bounds: TabBounds,
    corners: [f64; 4],
) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    if crate::browser::renderer(window).native == 0 {
        let _ = crate::browser::remember_main_macos_webview(app, window);
    }
    let renderer = crate::browser::renderer(window);
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let ok = misty_cef::live::reconcile_bounds_on_ui_thread(&tab_id, bounds, true);
        #[cfg(target_os = "macos")]
        {
            misty_cef::live::round_corners_on_ui_thread(&tab_id, corners);
            misty_cef::live::stack_on_ui_thread(renderer.native, renderer.overlay);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (renderer, corners);
        let _ = tx.send(ok);
    })
    .map_err(|e| e.to_string())?;
    rx.await
        .map_err(|_| "CEF reconcile channel closed.".to_owned())
}

pub fn hide_tab(app: &AppHandle, tab_id: String, replaced: bool) {
    let _ = app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        if replaced && misty_cef::chrome::leave_soon_on_ui_thread(&tab_id) {
            return;
        }
        #[cfg(not(target_os = "macos"))]
        let _ = replaced;
        let _ = misty_cef::live::hide_on_ui_thread(&tab_id);
    });
}

pub async fn navigate_tab(app: &AppHandle, tab_id: String, url: String) -> Result<bool, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let ok = misty_cef::live::navigate_on_ui_thread(&tab_id, &url);
        let _ = tx.send(ok);
    })
    .map_err(|e| e.to_string())?;
    rx.await
        .map_err(|_| "CEF navigate channel closed.".to_owned())
}

pub async fn go_back(app: &AppHandle, tab_id: String) -> Result<bool, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(misty_cef::live::go_back_on_ui_thread(&tab_id));
    })
    .map_err(|e| e.to_string())?;
    rx.await.map_err(|_| "CEF back channel closed.".to_owned())
}

pub async fn go_forward(app: &AppHandle, tab_id: String) -> Result<bool, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(misty_cef::live::go_forward_on_ui_thread(&tab_id));
    })
    .map_err(|e| e.to_string())?;
    rx.await
        .map_err(|_| "CEF forward channel closed.".to_owned())
}

pub async fn reload(app: &AppHandle, tab_id: String, ignore_cache: bool) -> Result<bool, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(misty_cef::live::reload_on_ui_thread(&tab_id, ignore_cache));
    })
    .map_err(|e| e.to_string())?;
    rx.await
        .map_err(|_| "CEF reload channel closed.".to_owned())
}

pub fn stop(app: &AppHandle, tab_id: String) {
    let _ = app.run_on_main_thread(move || {
        let _ = misty_cef::live::stop_on_ui_thread(&tab_id);
    });
}

pub async fn find(
    app: &AppHandle,
    tab_id: String,
    query: String,
    forward: bool,
    find_next: bool,
    stop: bool,
) -> Result<bool, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(misty_cef::live::find_on_ui_thread(
            &tab_id, &query, forward, find_next, stop,
        ));
    })
    .map_err(|e| e.to_string())?;
    rx.await.map_err(|_| "CEF find channel closed.".to_owned())
}

pub fn close_tab(app: &AppHandle, tab_id: String) {
    let _ = app.run_on_main_thread(move || {
        let _ = misty_cef::live::close_on_ui_thread(&tab_id);
    });
}

/// Keep pages under Misty's menus and dialogs while one is open over them.
#[cfg(target_os = "macos")]
pub async fn set_overlay(app: &AppHandle, window: &str) -> Result<(), String> {
    let renderer = crate::browser::renderer(window);
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        misty_cef::live::stack_on_ui_thread(renderer.native, renderer.overlay);
        let _ = tx.send(());
    })
    .map_err(|error| error.to_string())?;
    rx.await
        .map_err(|_| "The browser overlay channel closed.".to_owned())
}

pub fn downloads_dir() -> PathBuf {
    dirs::download_dir().unwrap_or_else(std::env::temp_dir)
}

/// Does something to an open page, or says that it is closed.
pub async fn on_page(
    app: &AppHandle,
    work: impl FnOnce() -> bool + Send + 'static,
) -> Result<(), String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(work());
    })
    .map_err(|error| error.to_string())?;
    match rx.await {
        Ok(true) => Ok(()),
        _ => Err("This page is closed.".to_owned()),
    }
}

pub async fn control(
    app: &AppHandle,
    tab_id: String,
    control: misty_cef::live::TabControl,
) -> Result<bool, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(misty_cef::live::control_on_ui_thread(&tab_id, control));
    })
    .map_err(|error| error.to_string())?;
    rx.await
        .map_err(|_| "The browser control channel closed.".to_owned())
}

pub async fn control_download(
    app: &AppHandle,
    id: String,
    action: &'static str,
) -> Result<bool, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(misty_cef::live::control_download_on_ui_thread(&id, action));
    })
    .map_err(|error| error.to_string())?;
    rx.await
        .map_err(|_| "The download control channel closed.".to_owned())
}

pub fn sync_webstore_state(
    app: &AppHandle,
    tab_id: String,
    installed: Vec<String>,
    adding: Option<String>,
) {
    let _ = app.run_on_main_thread(move || {
        let _ = misty_cef::live::sync_webstore_state_on_ui_thread(
            &tab_id,
            &installed,
            adding.as_deref(),
        );
    });
}

fn key_name(code: i32) -> Option<(String, String)> {
    let named = |code: &str, name: &str| Some((code.to_owned(), name.to_owned()));
    match code {
        0x08 => named("Backspace", "Backspace"),
        0x09 => named("Tab", "Tab"),
        0x0D => named("Enter", "Enter"),
        0x1B => named("Escape", "Escape"),
        0x21 => named("PageUp", "PageUp"),
        0x22 => named("PageDown", "PageDown"),
        0x25 => named("ArrowLeft", "ArrowLeft"),
        0x26 => named("ArrowUp", "ArrowUp"),
        0x27 => named("ArrowRight", "ArrowRight"),
        0x28 => named("ArrowDown", "ArrowDown"),
        0x30..=0x39 => {
            let digit = char::from(code as u8);
            Some((format!("Digit{digit}"), digit.to_string()))
        }
        0x41..=0x5A => {
            let letter = char::from(code as u8);
            Some((format!("Key{letter}"), letter.to_string()))
        }
        0x7B => named("F12", "F12"),
        0xBA => named("Semicolon", ";"),
        0xBB => named("Equal", "Plus"),
        0xBC => named("Comma", "Comma"),
        0xBD => named("Minus", "Minus"),
        0xBE => named("Period", "Period"),
        0xBF => named("Slash", "/"),
        0xC0 => named("Backquote", "Grave"),
        0xDB => named("BracketLeft", "LeftBracket"),
        0xDC => named("Backslash", "Backslash"),
        0xDD => named("BracketRight", "RightBracket"),
        0xDE => named("Quote", "'"),
        _ => None,
    }
}

fn shortcut_of(key: &misty_cef::KeyPress, name: &str) -> String {
    [
        (key.ctrl, "Ctrl"),
        (key.alt, "Alt"),
        (key.shift && name != "Plus", "Shift"),
        (key.meta, "Cmd"),
        (true, name),
    ]
    .into_iter()
    .filter_map(|(held, label)| held.then_some(label))
    .collect::<Vec<_>>()
    .join("+")
}

/// Misty's own shortcuts still work while a page has the keyboard.
pub fn attach_shortcuts(app: AppHandle, manager: &CefBrowserManager) {
    use tauri::Emitter;
    manager.set_key_sink(Arc::new(move |key| {
        if key.windows_key_code == 0x1B && key.tab_id.starts_with(misty_cef::live::POPUP) {
            close_tab(&app, key.tab_id);
            return true;
        }
        if key.windows_key_code == 0x7B
            && !key.ctrl
            && !key.alt
            && !key.shift
            && !key.meta
            && !key.repeat
            && !key.tab_id.starts_with(misty_cef::live::POPUP)
        {
            let tab_id = key.tab_id;
            let _ = app.run_on_main_thread(move || {
                let _ = misty_cef::live::control_on_ui_thread(
                    &tab_id,
                    misty_cef::live::TabControl::ToggleDevTools,
                );
            });
            return true;
        }
        if misty_cef::previews::is(&key.tab_id) {
            return crate::browser::pages::create::take_preview_key(&app, &key);
        }
        let Some((code, name)) = key_name(key.windows_key_code) else {
            return false;
        };
        let shortcut = shortcut_of(&key, &name);
        let Some(state) = app.try_state::<crate::browser::BrowserSessionState>() else {
            return false;
        };
        let bound = crate::browser::input::shortcuts::current_shortcut_bindings(&state)
            .into_iter()
            .any(|binding| {
                binding.shortcut == shortcut && (binding.allow_in_editable || !key.editable)
            });
        if !bound {
            return false;
        }
        let character = key
            .character
            .filter(|character| !character.is_control())
            .map(String::from)
            .unwrap_or(name);
        let window = state
            .sessions
            .lock()
            .ok()
            .and_then(|sessions| sessions.get(&key.tab_id).map(|page| page.window.clone()))
            .unwrap_or_default();
        let _ = app.emit_to(
            window,
            "misty://browser-shortcut",
            serde_json::json!({
                "id": key.tab_id,
                "key": character,
                "code": code,
                "altKey": key.alt,
                "ctrlKey": key.ctrl,
                "metaKey": key.meta,
                "shiftKey": key.shift,
                "repeat": key.repeat,
                "editable": key.editable,
            }),
        );
        true
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: i32, shift: bool, meta: bool) -> misty_cef::KeyPress {
        misty_cef::KeyPress {
            tab_id: "page".into(),
            windows_key_code: code,
            character: None,
            shift,
            ctrl: false,
            alt: false,
            meta,
            repeat: false,
            editable: false,
        }
    }

    #[test]
    fn keys_read_as_the_shortcuts_settings_save() {
        for (code, shift, expected) in [
            (0x54, false, "Cmd+T"),
            (0x54, true, "Shift+Cmd+T"),
            (0xDB, false, "Cmd+LeftBracket"),
            (0xBB, true, "Cmd+Plus"),
        ] {
            let (_, name) = key_name(code).unwrap();
            assert_eq!(shortcut_of(&press(code, shift, true), &name), expected);
        }
    }
}
