#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::{AppHandle, Runtime, Webview};

#[cfg(target_os = "macos")]
use objc2::runtime::AnyObject;
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior, NSWindowTitleVisibility};

#[cfg(target_os = "macos")]
use super::mac_traffic_lights::{
    hold_traffic_lights, position_traffic_lights, release_traffic_lights_later,
};

#[cfg(target_os = "macos")]
#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {}

#[tauri::command]
pub fn enable_modern_window_style<R: Runtime>(
    _app: AppHandle<R>,
    window: Webview<R>,
    corner_radius: Option<f64>,
    offset_x: Option<f64>,
    offset_y: Option<f64>,
) -> Result<(), String> {
    let radius = corner_radius.unwrap_or(10.0);

    #[cfg(target_os = "macos")]
    {
        let _ = (radius, offset_x, offset_y);
        window.set_auto_resize(false).map_err(|e| e.to_string())?;
        let ns_window = window.window().ns_window().map_err(|e| e.to_string())? as usize;

        window
            .run_on_main_thread(move || unsafe {
                let Some(win) = (ns_window as *const NSWindow).as_ref() else {
                    return;
                };
                if let Some(content_view) = win.contentView() {
                    configure_main_renderer_resize(&content_view);
                }
                apply_modern_window_style(win);
                position_traffic_lights(
                    ns_window as *mut AnyObject,
                    offset_x.unwrap_or(-4.0),
                    offset_y.unwrap_or(0.0),
                );
            })
            .map_err(|e| e.to_string())?;

        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (radius, offset_x, offset_y);
        #[cfg(not(windows))]
        let _ = &window;
        #[cfg(windows)]
        apply_windows_rounded_corners(&window);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
unsafe fn apply_modern_window_style(ns_window: &NSWindow) {
    ns_window.setTitlebarAppearsTransparent(true);
    ns_window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    ns_window.setMovable(true);
    ns_window.setHasShadow(true);
    let mut collection_behavior = ns_window.collectionBehavior();
    collection_behavior.remove(NSWindowCollectionBehavior::FullScreenAuxiliary);
    collection_behavior.insert(NSWindowCollectionBehavior::FullScreenPrimary);
    ns_window.setCollectionBehavior(collection_behavior);
}

#[cfg(target_os = "macos")]
unsafe fn configure_main_renderer_resize(view: &objc2_app_kit::NSView) {
    use objc2_app_kit::NSAutoresizingMaskOptions;
    configure_continuous_live_resize(view);
    if let Some(window) = view.window() {
        window.setPreservesContentDuringLiveResize(false);
    }
    if let Some(parent) = view.superview() {
        parent.setAutoresizesSubviews(true);
        view.setFrame(parent.bounds());
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
    }
}

#[cfg(target_os = "macos")]
pub(crate) unsafe fn configure_continuous_live_resize(view: &objc2_app_kit::NSView) {
    use objc2_app_kit::NSViewLayerContentsRedrawPolicy;

    view.setLayerContentsRedrawPolicy(NSViewLayerContentsRedrawPolicy::DuringViewResize);
    view.setNeedsDisplay(true);
    for child in view.subviews().iter() {
        configure_continuous_live_resize(&child);
    }
}

static READY_WINDOWS: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

fn mark_ready(label: &str) {
    if let Ok(mut ready) = READY_WINDOWS.lock() {
        ready.insert(label.to_owned());
    }
}

pub fn window_revealed(label: &str) -> bool {
    READY_WINDOWS
        .lock()
        .is_ok_and(|ready| ready.contains(label))
}

pub fn forget_window(label: &str) {
    if let Ok(mut ready) = READY_WINDOWS.lock() {
        ready.remove(label);
    }
}

pub fn main_window_ready() -> bool {
    READY_WINDOWS.lock().is_ok_and(|ready| !ready.is_empty())
}

#[tauri::command]
pub async fn reveal_main_window<R: Runtime>(webview: tauri::Webview<R>) -> Result<(), String> {
    let label = webview.label().to_owned();
    if !crate::browser::app_windows::is_app_window(&label) {
        return Ok(());
    }
    if crate::app::lifecycle::is_hidden_bot_browser() {
        mark_ready(&label);
        crate::app::first_draw::drawn();
        return Ok(());
    }
    if window_revealed(&label) {
        crate::app::first_draw::drawn();
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        webview
            .set_auto_resize(false)
            .map_err(|error| error.to_string())?;
        let ns_window = webview
            .window()
            .ns_window()
            .map_err(|error| error.to_string())? as usize;
        let (send, receive) = tokio::sync::oneshot::channel();
        let revealed = label.clone();
        webview
            .run_on_main_thread(move || unsafe {
                let mut held = false;
                if !window_revealed(&label) {
                    if let Some(win) = (ns_window as *const NSWindow).as_ref() {
                        if let Some(content_view) = win.contentView() {
                            configure_main_renderer_resize(&content_view);
                        }
                        apply_modern_window_style(win);
                        held = hold_traffic_lights(ns_window as *mut AnyObject);
                        win.displayIfNeeded();
                        mark_ready(&label);
                        win.makeKeyAndOrderFront(None);
                    }
                }
                let _ = send.send(held);
            })
            .map_err(|error| error.to_string())?;
        let held = receive.await.map_err(|error| error.to_string())?;
        crate::browser::app_windows::window_geometry::shown(&revealed);
        if held {
            release_traffic_lights_later(webview);
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let window = webview.window();
        mark_ready(&label);
        window.show().map_err(|error| error.to_string())?;
        window.set_focus().map_err(|error| error.to_string())?;
    }
    crate::app::first_draw::drawn();
    Ok(())
}

#[cfg(windows)]
fn apply_windows_rounded_corners<R: Runtime>(window: &Webview<R>) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        DWM_WINDOW_CORNER_PREFERENCE,
    };

    if let Ok(hwnd) = window.window().hwnd() {
        let preference: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd.0 as HWND,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &preference as *const DWM_WINDOW_CORNER_PREFERENCE as *const core::ffi::c_void,
                core::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            );
        }
    }
}
