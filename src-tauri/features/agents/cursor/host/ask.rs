use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use permissions::Permission;
use tauri::{WebviewUrl, WebviewWindowBuilder};

pub(super) const ASK_LABEL: &str = "misty-tutor-ask";
const WIDTH: f64 = 640.0;
const HEIGHT: f64 = 64.0;
const MOST_SHOTS: usize = 4;
const SHOT_SIDE: f64 = 1568.0;
const SHOT_BYTES: usize = 12_000_000;
const BOTTOM: f64 = 45.0;
const MOST_CHARACTERS: usize = 4_000;

#[cfg(target_os = "macos")]
thread_local! {
    static BEFORE: std::cell::RefCell<Option<objc2::rc::Retained<objc2_app_kit::NSRunningApplication>>> =
        const { std::cell::RefCell::new(None) };
}
#[cfg(windows)]
static BEFORE: Mutex<isize> = Mutex::new(0);

#[cfg(target_os = "macos")]
const NOTED_FOR: Duration = Duration::from_secs(10);
#[cfg(target_os = "macos")]
thread_local! {
    static NOTED: std::cell::RefCell<Option<(objc2::rc::Retained<objc2_app_kit::NSRunningApplication>, Instant)>> =
        const { std::cell::RefCell::new(None) };
}

pub(super) fn note_front(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.run_on_main_thread(|| {
        let front = objc2_app_kit::NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .filter(|app| app.processIdentifier() != std::process::id() as i32);
        if let Some(front) = front {
            NOTED.with(|noted| *noted.borrow_mut() = Some((front, Instant::now())));
        }
    });
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

pub(super) fn open(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Err(message) = show(&handle) {
            eprintln!("[companion] text box: {message}");
        }
    });
}

fn show(app: &AppHandle) -> Result<(), String> {
    remember_front();
    let window = match app.get_webview_window(ASK_LABEL) {
        Some(window) => window,
        None => {
            WebviewWindowBuilder::new(app, ASK_LABEL, WebviewUrl::App("companion.html#ask".into()))
                .title("Ask Misty")
                .transparent(true)
                .decorations(false)
                .shadow(false)
                .resizable(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible(false)
                .inner_size(WIDTH, HEIGHT)
                .build()
                .map_err(|e| e.to_string())?
        }
    };
    if let Some(place) = bottom_center(&window) {
        let _ = window.set_position(place);
    }
    window.show().map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    if let Ok(native) = window.ns_window() {
        // SAFETY: a live NSWindow of this app, on the main thread.
        unsafe { (*(native as *mut objc2_app_kit::NSWindow)).setLevel(1001) };
    }
    window.set_focus().map_err(|e| e.to_string())?;
    let _ = window.emit("misty://tutor-ask-open", ());
    capturing(app, true);
    Ok(())
}

fn bottom_center(window: &tauri::WebviewWindow) -> Option<tauri::PhysicalPosition<i32>> {
    let (x, y) = platform::cursor()?;
    let monitors = window.available_monitors().ok()?;
    let holds = |monitor: &&tauri::Monitor| {
        let points = if cfg!(target_os = "macos") {
            monitor.scale_factor()
        } else {
            1.0
        };
        let left = f64::from(monitor.position().x) / points;
        let top = f64::from(monitor.position().y) / points;
        let width = f64::from(monitor.size().width) / points;
        let height = f64::from(monitor.size().height) / points;
        x >= left && x < left + width && y >= top && y < top + height
    };
    let monitor = monitors.iter().find(holds).or(monitors.first())?;
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let left = f64::from(area.position.x) + (f64::from(area.size.width) - WIDTH * scale) / 2.0;
    let top = f64::from(area.position.y) + f64::from(area.size.height) - (HEIGHT + BOTTOM) * scale;
    Some(tauri::PhysicalPosition::new(
        left.round() as i32,
        top.round() as i32,
    ))
}

fn capturing(app: &AppHandle, on: bool) {
    host_state(app).asking.store(on, Ordering::SeqCst);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if on && !OVERLAYS_WANTED.swap(true, Ordering::SeqCst) {
            let _ = rebuild(&app).await;
        }
        let _ = on_main(&app, |app| {
            let state = host_state(&app);
            let on = state.asking.load(Ordering::SeqCst);
            let showing = state
                .data
                .lock()
                .is_ok_and(|data| shown(&data.presentation));
            for (label, window) in app.webview_windows() {
                if !label.starts_with(PREFIX) || label == "misty-cursor-controls" {
                    continue;
                }
                if on {
                    platform::show_overlay(&window);
                } else if !showing {
                    let _ = window.hide();
                }
                let _ = platform::take_pointer(&window.as_ref().window(), on);
                let _ = window.emit("misty://tutor-ask-capture", json!({ "on": on }));
            }
            Ok(())
        })
        .await;
    });
}

fn close(app: &AppHandle) {
    capturing(app, false);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(ASK_LABEL) {
            let _ = window.hide();
        }
        restore_front();
    });
}

#[tauri::command]
pub fn cursor_companion_ask_dismiss(webview: Webview, app: AppHandle) -> Result<(), String> {
    require_overlay(&webview)?;
    close(&app);
    Ok(())
}

#[tauri::command]
pub async fn cursor_companion_ask_shot(
    webview: Webview,
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    require_overlay(&webview)?;
    if !host_state(&app).asking.load(Ordering::SeqCst) {
        return Err("The cursor's text box isn't open.".into());
    }
    if ![x, y, width, height].iter().all(|value| value.is_finite()) || width < 8.0 || height < 8.0 {
        return Err("Drag out a larger part of the screen.".into());
    }
    let display_id: u32 = webview
        .label()
        .strip_prefix(PREFIX)
        .and_then(|id| id.parse().ok())
        .ok_or("That display isn't known.")?;
    if !permissions::ensure_async(&app, Permission::ScreenCapture).await {
        return Err(super::capture::SCREEN_CAPTURE_OFF.into());
    }
    let shot = tauri::async_runtime::spawn_blocking(move || {
        platform::screen_access()?;
        let monitor = xcap::Monitor::all()
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|m| m.id().ok() == Some(display_id))
            .ok_or("Display disconnected")?;
        capture_region(&monitor, (x, y, width, height), SHOT_SIDE)
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit_to(
        ASK_LABEL,
        "misty://tutor-ask-shot",
        json!({
            "dataUrl": format!("data:image/jpeg;base64,{}", STANDARD.encode(&shot.bytes)),
            "width": shot.width,
            "height": shot.height,
        }),
    );
    if let Some(window) = app.get_webview_window(ASK_LABEL) {
        let _ = window.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub fn cursor_companion_ask_close(
    webview: Webview,
    app: AppHandle,
    text: String,
    images: Option<Vec<String>>,
) -> Result<(), String> {
    if webview.label() != ASK_LABEL {
        return Err("Only the cursor's text box can send to it.".into());
    }
    close(&app);
    let images: Vec<String> = images
        .unwrap_or_default()
        .into_iter()
        .filter(|image| image.starts_with("data:image/") && image.len() <= SHOT_BYTES)
        .take(MOST_SHOTS)
        .collect();
    let text: String = text.trim().chars().take(MOST_CHARACTERS).collect();
    let state = host_state(&app);
    if text.is_empty() || !state.enabled.load(Ordering::SeqCst) {
        return Ok(());
    }
    state.trail.lock().unwrap().clear();
    let turn = state.turn.fetch_add(1, Ordering::SeqCst) + 1;
    crate::browser::app_windows::emit_to_primary(
        &app,
        "misty://cursor-ask",
        json!({"turn": turn, "text": text, "images": images}),
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn remember_front() {
    let front = objc2_app_kit::NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .filter(|app| app.processIdentifier() != std::process::id() as i32)
        .or_else(|| {
            NOTED.with(|noted| {
                noted
                    .borrow_mut()
                    .take()
                    .filter(|(_, at)| at.elapsed() <= NOTED_FOR)
                    .map(|(app, _)| app)
            })
        });
    BEFORE.with(|before| *before.borrow_mut() = front);
}

#[cfg(target_os = "macos")]
fn restore_front() {
    BEFORE.with(|before| {
        if let Some(app) = before.borrow_mut().take() {
            app.activateWithOptions(objc2_app_kit::NSApplicationActivationOptions::empty());
        }
    });
}

#[cfg(windows)]
fn remember_front() {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    *BEFORE.lock().unwrap() = unsafe { GetForegroundWindow() } as isize;
}

#[cfg(windows)]
fn restore_front() {
    use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    let hwnd = std::mem::take(&mut *BEFORE.lock().unwrap());
    if hwnd != 0 {
        unsafe { SetForegroundWindow(hwnd as _) };
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn remember_front() {}

#[cfg(not(any(target_os = "macos", windows)))]
fn restore_front() {}
