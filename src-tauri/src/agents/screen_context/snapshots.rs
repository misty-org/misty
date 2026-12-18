use crate::agents::local_drafts::{self, Owner};
use crate::browser::profiles;
use base64::Engine as _;
use chrono::Utc;
use serde::{Deserialize, Serialize};

const CHANGED: &str = "The selected window changed. Choose it again.";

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
    // Old hosts don't advertise this. The picker may never fall back to
    // their unscoped capture path, which did not check the PID or title.
    #[serde(default)]
    pub verified_target: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WindowTarget {
    app_name: String,
    title: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CaptureWindowSnapshotRequest {
    pub window_id: Option<u32>,
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub include_text: Option<bool>,
    #[serde(default)]
    expected: Option<WindowTarget>,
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
    #[serde(default)]
    pub verified_target: bool,
}

fn exact_target(
    request: &CaptureWindowSnapshotRequest,
    window_id: u32,
    pid: u32,
    app: &str,
    title: &str,
    minimized: bool,
) -> Result<(), String> {
    let target = request.expected.as_ref().ok_or(CHANGED)?;
    if request.include_text != Some(false)
        || window_id == 0
        || request.window_id != Some(window_id)
        || pid == 0
        || request.pid != Some(pid)
        || app.trim().is_empty()
        || target.app_name != app
        || title.trim().is_empty()
        || target.title != title
        || minimized
    {
        return Err(CHANGED.into());
    }
    Ok(())
}

#[cfg(any(target_os = "macos", windows))]
fn check_target(
    request: &CaptureWindowSnapshotRequest,
    target: &xcap::Window,
) -> Result<(), String> {
    exact_target(
        request,
        target.id().map_err(|_| CHANGED)?,
        target.pid().map_err(|_| CHANGED)?,
        &target.app_name().map_err(|_| CHANGED)?,
        &target.title().map_err(|_| CHANGED)?,
        target.is_minimized().map_err(|_| CHANGED)?,
    )
}

#[tauri::command]
pub(crate) async fn misty_list_os_windows(
    window: tauri::Webview,
    owner: Owner,
) -> Result<Vec<OsWindowInfo>, String> {
    if !crate::browser::app_windows::is_person_window(window.label()) {
        return Err("Screen context is available only to Misty.".into());
    }
    #[cfg(target_os = "macos")]
    crate::computer_use::driver::require_screen_recording()?;
    #[cfg(any(target_os = "macos", windows))]
    {
        let epoch = profiles::account_epoch();
        let label = window.label().to_owned();
        let _lease = profiles::browser_lifecycle().read().await;
        tokio::task::spawn_blocking(move || {
            local_drafts::verify(&label, &owner, epoch)?;
            let windows = xcap::Window::all()
                .map_err(|err| format!("Couldn't enumerate OS windows: {err}"))?;
            let mut result = Vec::new();
            let mut seen = std::collections::HashSet::new();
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
                let id = win.id().unwrap_or(0);
                if id != 0 && !seen.insert(id) {
                    return Err(CHANGED.into());
                }
                result.push(OsWindowInfo {
                    id,
                    app_name,
                    title,
                    pid: win.pid().unwrap_or(0),
                    x: win.x().unwrap_or(0),
                    y: win.y().unwrap_or(0),
                    width,
                    height,
                    is_minimized: win.is_minimized().unwrap_or(true),
                    verified_target: true,
                });
            }
            local_drafts::verify(&label, &owner, epoch)?;
            Ok(result)
        })
        .await
        .map_err(|err| err.to_string())?
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = owner;
        Err("OS window listing is supported on macOS and Windows.".into())
    }
}

#[tauri::command]
pub(crate) async fn misty_capture_window_snapshot(
    window: tauri::Webview,
    request: CaptureWindowSnapshotRequest,
    owner: Owner,
) -> Result<WindowSnapshot, String> {
    if !crate::browser::app_windows::is_person_window(window.label()) {
        return Err("Screen context is available only to Misty.".into());
    }
    #[cfg(target_os = "macos")]
    crate::computer_use::driver::require_screen_recording()?;
    #[cfg(any(target_os = "macos", windows))]
    {
        if request.expected.is_none() || request.window_id.is_none() {
            return Err(CHANGED.into());
        }
        let epoch = profiles::account_epoch();
        let label = window.label().to_owned();
        let _lease = profiles::browser_lifecycle().read().await;
        tokio::task::spawn_blocking(move || {
            local_drafts::verify(&label, &owner, epoch)?;
            let wanted_id = request.window_id.ok_or(CHANGED)?;
            let windows = xcap::Window::all()
                .map_err(|err| format!("Couldn't enumerate OS windows: {err}"))?;
            let mut matches: Vec<_> = windows
                .into_iter()
                .filter(|w| w.id().ok() == Some(wanted_id))
                .collect();
            if matches.len() != 1 {
                return Err(CHANGED.into());
            }
            let target = matches.pop().ok_or(CHANGED)?;

            let win_id = target.id().unwrap_or(0);
            let app_name = target.app_name().unwrap_or_default();
            let title = target.title().unwrap_or_default();
            let pid = target.pid().unwrap_or(0);

            exact_target(
                &request,
                win_id,
                pid,
                &app_name,
                &title,
                target.is_minimized().map_err(|_| CHANGED)?,
            )?;
            local_drafts::verify(&label, &owner, epoch)?;
            let rgba = target
                .capture_image()
                .map_err(|err| format!("Couldn't capture window bitmap: {err}"))?;
            let dyn_img = image::DynamicImage::ImageRgba8(rgba);
            let resized = if dyn_img.width() > 1600 || dyn_img.height() > 1600 {
                dyn_img.resize(1600, 1600, image::imageops::FilterType::Triangle)
            } else {
                dyn_img
            };
            let width = resized.width();
            let height = resized.height();
            let mut png_bytes = Vec::new();
            resized
                .write_to(
                    &mut std::io::Cursor::new(&mut png_bytes),
                    image::ImageFormat::Png,
                )
                .map_err(|err| format!("Couldn't encode snapshot PNG: {err}"))?;
            if png_bytes.len() > 10 * 1024 * 1024 {
                return Err("Window snapshot exceeds the 10 MiB size limit.".into());
            }
            let data_url = format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&png_bytes)
            );

            check_target(&request, &target)?;
            local_drafts::verify(&label, &owner, epoch)?;
            Ok(WindowSnapshot {
                window_id: win_id,
                app_name,
                title,
                pid,
                width,
                height,
                data_url,
                extracted_text: String::new(),
                captured_at: Utc::now().to_rfc3339(),
                verified_target: true,
            })
        })
        .await
        .map_err(|err| err.to_string())?
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (request, owner);
        Err("OS window snapshots are supported on macOS and Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker_request() -> CaptureWindowSnapshotRequest {
        serde_json::from_value(serde_json::json!({
            "windowId": 18, "pid": 71, "includeText": false,
            "expected": { "title": "Document", "appName": "Viewer" }
        }))
        .unwrap()
    }

    #[test]
    fn snapshot_matches_the_exact_selected_window_only() {
        let request = picker_request();
        assert!(exact_target(&request, 18, 71, "Viewer", "Document", false).is_ok());
        for (window_id, pid, app, title, minimized) in [
            (19, 71, "Viewer", "Document", false),
            (18, 72, "Viewer", "Document", false),
            (18, 71, "Editor", "Document", false),
            (18, 71, "Viewer", "Another", false),
            (18, 71, "Viewer", "Document", true),
            (0, 71, "Viewer", "Document", false),
            (18, 0, "Viewer", "Document", false),
        ] {
            assert_eq!(
                exact_target(&request, window_id, pid, app, title, minimized),
                Err(CHANGED.to_owned())
            );
        }
    }

    #[test]
    fn scoped_picker_must_explicitly_disable_text_and_provide_both_ids() {
        let mut request = picker_request();
        for include in [Some(true), None] {
            request.include_text = include;
            assert!(exact_target(&request, 18, 71, "Viewer", "Document", false).is_err());
        }
        request = picker_request();
        request.window_id = None;
        assert!(exact_target(&request, 18, 71, "Viewer", "Document", false).is_err());
        request = picker_request();
        request.pid = None;
        assert!(exact_target(&request, 18, 71, "Viewer", "Document", false).is_err());
        request = picker_request();
        request.expected = None;
        assert!(exact_target(&request, 18, 71, "Viewer", "Document", false).is_err());
    }

    #[test]
    fn snapshot_request_rejects_unknown_fields() {
        let parsed: Result<CaptureWindowSnapshotRequest, _> = serde_json::from_value(
            serde_json::json!({
                "windowId": 18,
                "pid": 71,
                "includeText": false,
                "expected": { "title": "Document", "appName": "Viewer" },
                "unexpected": true
            }),
        );
        assert!(parsed.is_err());
    }
}
