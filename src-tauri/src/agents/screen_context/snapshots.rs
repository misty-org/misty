use base64::Engine as _;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OsWindowInfo {
    pub id: u32,
    pub app_name: String,
    pub title: String,
    pub pid: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub is_minimized: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureWindowSnapshotRequest {
    pub window_id: Option<u32>,
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub include_text: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSnapshot {
    pub window_id: u32,
    pub app_name: String,
    pub title: String,
    pub pid: u32,
    pub width: u32,
    pub height: u32,
    pub data_url: String,
    pub extracted_text: String,
    pub captured_at: String,
}

#[tauri::command]
pub async fn misty_list_os_windows(window: tauri::Webview) -> Result<Vec<OsWindowInfo>, String> {
    if !crate::browser::app_windows::is_person_window(window.label()) {
        return Err("Screen context is available only to Misty.".into());
    }
    #[cfg(any(target_os = "macos", windows))]
    {
        tokio::task::spawn_blocking(|| {
            let windows = xcap::Window::all()
                .map_err(|err| format!("Couldn't enumerate OS windows: {err}"))?;
            let mut result = Vec::new();
            for win in windows {
                let width = win.width().unwrap_or(0);
                let height = win.height().unwrap_or(0);
                if width < 80 || height < 60 {
                    continue;
                }
                let app_name = win.app_name().unwrap_or_default();
                let title = win.title().unwrap_or_default();
                if app_name.is_empty() && title.is_empty() {
                    continue;
                }
                result.push(OsWindowInfo {
                    id: win.id().unwrap_or(0),
                    app_name,
                    title,
                    pid: win.pid().unwrap_or(0),
                    x: win.x().unwrap_or(0),
                    y: win.y().unwrap_or(0),
                    width,
                    height,
                    is_minimized: win.is_minimized().unwrap_or(false),
                });
            }
            Ok(result)
        })
        .await
        .map_err(|err| err.to_string())?
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Err("OS window listing is supported on macOS and Windows.".into())
    }
}

#[tauri::command]
pub async fn misty_capture_window_snapshot(
    window: tauri::Webview,
    request: CaptureWindowSnapshotRequest,
) -> Result<WindowSnapshot, String> {
    if !crate::browser::app_windows::is_person_window(window.label()) {
        return Err("Screen context is available only to Misty.".into());
    }
    #[cfg(any(target_os = "macos", windows))]
    {
        tokio::task::spawn_blocking(move || {
            let windows = xcap::Window::all()
                .map_err(|err| format!("Couldn't enumerate OS windows: {err}"))?;
            let target = windows
                .into_iter()
                .find(|w| {
                    if let Some(id) = request.window_id {
                        w.id().ok() == Some(id)
                    } else if let Some(pid) = request.pid {
                        w.pid().ok() == Some(pid)
                    } else {
                        w.is_minimized().ok() == Some(false) && w.width().unwrap_or(0) > 100
                    }
                })
                .ok_or_else(|| "Selected OS window is no longer available.".to_owned())?;

            let win_id = target.id().unwrap_or(0);
            let app_name = target.app_name().unwrap_or_default();
            let title = target.title().unwrap_or_default();
            let pid = target.pid().unwrap_or(0);

            let rgba = target
                .capture_image()
                .map_err(|err| format!("Couldn't capture window bitmap: {err}"))?;
            let dyn_img = image::DynamicImage::ImageRgba8(rgba);
            let resized = if dyn_img.width() > 1600 {
                dyn_img.resize(1600, 1600, image::imageops::FilterType::Triangle)
            } else {
                dyn_img
            };
            let width = resized.width();
            let height = resized.height();
            let mut png_bytes = Vec::new();
            resized
                .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
                .map_err(|err| format!("Couldn't encode snapshot PNG: {err}"))?;
            let data_url = format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&png_bytes)
            );

            let extracted_text = if request.include_text.unwrap_or(true) {
                extract_window_accessibility_text(pid, win_id)
            } else {
                String::new()
            };

            Ok(WindowSnapshot {
                window_id: win_id,
                app_name,
                title,
                pid,
                width,
                height,
                data_url,
                extracted_text,
                captured_at: Utc::now().to_rfc3339(),
            })
        })
        .await
        .map_err(|err| err.to_string())?
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = request;
        Err("OS window snapshots are supported on macOS and Windows.".into())
    }
}

#[cfg(target_os = "macos")]
fn extract_window_accessibility_text(pid: u32, _window_id: u32) -> String {
    use core_foundation::{
        array::CFArray,
        base::{CFType, TCFType},
        string::CFString,
    };
    use std::ffi::c_void;

    if pid == 0 {
        return String::new();
    }

    type AXUIElementRef = *const c_void;

    extern "C" {
        fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
        fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: *const c_void,
            value: *mut *const c_void,
        ) -> i32;
        fn CFRelease(cf: *const c_void);
    }

    fn copy_attr(el: AXUIElementRef, attr: &str) -> Option<CFType> {
        let cf_attr = CFString::new(attr);
        let mut out: *const c_void = std::ptr::null();
        let err = unsafe {
            AXUIElementCopyAttributeValue(
                el,
                cf_attr.as_concrete_TypeRef() as *const c_void,
                &mut out,
            )
        };
        if err != 0 || out.is_null() {
            return None;
        }
        Some(unsafe { CFType::wrap_under_create_rule(out) })
    }

    fn walk(
        el: AXUIElementRef,
        depth: usize,
        visited: &mut usize,
        lines: &mut Vec<String>,
    ) {
        if depth > 6 || *visited > 250 || lines.len() >= 120 {
            return;
        }
        *visited += 1;

        for attr in ["AXTitle", "AXValue", "AXDescription"] {
            if let Some(val) = copy_attr(el, attr) {
                if let Some(s) = val.downcast::<CFString>() {
                    let trimmed = s.to_string().trim().to_owned();
                    if !trimmed.is_empty() && trimmed.len() <= 500 && !lines.contains(&trimmed) {
                        lines.push(trimmed);
                    }
                }
            }
        }

        if let Some(children_val) = copy_attr(el, "AXChildren") {
            if let Some(arr) = children_val.downcast::<CFArray<*const c_void>>() {
                for idx in 0..arr.len().min(60) {
                    if let Some(child_ref) = arr.get(idx) {
                        let child_ptr = *child_ref;
                        if !child_ptr.is_null() {
                            walk(child_ptr, depth + 1, visited, lines);
                        }
                    }
                }
            }
        }
    }

    let app_el = unsafe { AXUIElementCreateApplication(pid as i32) };
    if app_el.is_null() {
        return String::new();
    }
    let mut visited = 0usize;
    let mut lines = Vec::new();
    if let Some(focused) = copy_attr(app_el, "AXFocusedWindow") {
        walk(focused.as_CFTypeRef(), 0, &mut visited, &mut lines);
    } else {
        walk(app_el, 0, &mut visited, &mut lines);
    }
    unsafe { CFRelease(app_el) };
    lines.join("\n")
}

#[cfg(windows)]
fn extract_window_accessibility_text(_pid: u32, window_id: u32) -> String {
    use windows::Win32::{
        Foundation::HWND,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
        },
        UI::Accessibility::{
            CUIAutomation, IUIAutomation, TreeScope_Subtree,
        },
    };
    if window_id == 0 {
        return String::new();
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(automation): Result<IUIAutomation, _> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        else {
            return String::new();
        };
        let Ok(root) = automation.ElementFromHandle(HWND(window_id as isize as *mut _)) else {
            return String::new();
        };
        let Ok(cond) = automation.CreateTrueCondition() else {
            return String::new();
        };
        let Ok(arr) = root.FindAll(TreeScope_Subtree, &cond) else {
            return String::new();
        };
        let len = arr.Length().unwrap_or(0).min(200);
        let mut lines = Vec::new();
        for i in 0..len {
            if let Ok(el) = arr.GetElement(i) {
                if let Ok(name) = el.CurrentName() {
                    let trimmed = name.to_string().trim().to_owned();
                    if !trimmed.is_empty() && trimmed.len() <= 500 && !lines.contains(&trimmed) {
                        lines.push(trimmed);
                    }
                }
            }
        }
        lines.join("\n")
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn extract_window_accessibility_text(_pid: u32, _window_id: u32) -> String {
    String::new()
}
