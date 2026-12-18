use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use tauri::Webview;
use tauri_plugin_dialog::DialogExt;

use crate::project::person_window;

pub const MAX_SAVE_AS_BYTES: usize = 64 * 1024 * 1024;

pub fn sanitize_suggested_name(raw: Option<&str>) -> String {
    let trimmed = raw.unwrap_or("").trim();
    if trimmed.is_empty() || trimmed.contains("..") {
        return "download".to_owned();
    }
    let clean: String = trimmed
        .chars()
        .filter(|ch| !matches!(ch, '/' | '\\' | '\0') && !ch.is_control())
        .take(255)
        .collect();
    let stripped = clean.trim_matches('.').trim();
    if stripped.is_empty() || stripped.contains("..") {
        "download".to_owned()
    } else {
        stripped.to_owned()
    }
}

#[tauri::command]
pub async fn ext_files_save_as(
    webview: Webview,
    suggested_name: Option<String>,
    data_base64: String,
) -> Result<bool, String> {
    person_window(&webview)?;
    let max_b64 = (MAX_SAVE_AS_BYTES / 3 + 2) * 4;
    if data_base64.len() > max_b64 {
        return Err("File exceeds the 64 MiB plugin save limit.".into());
    }
    let bytes = BASE64
        .decode(data_base64.as_bytes())
        .map_err(|_| "Invalid base64 payload.".to_owned())?;
    if bytes.len() > MAX_SAVE_AS_BYTES {
        return Err("File exceeds the 64 MiB plugin save limit.".into());
    }
    let suggestion = sanitize_suggested_name(suggested_name.as_deref());
    let (tx, rx) = tokio::sync::oneshot::channel();
    webview
        .dialog()
        .file()
        .set_parent(&webview.window())
        .set_title("Save file")
        .set_file_name(suggestion)
        .save_file(move |path| {
            let _ = tx.send(path);
        });
    let Some(path) = rx.await.map_err(|_| "The save dialog was interrupted.")? else {
        return Ok(false);
    };
    let path = path.into_path().map_err(|_| "Choose a local file.")?;
    if !path.is_absolute() {
        return Err("Choose a local file.".into());
    }
    tokio::task::spawn_blocking(move || std::fs::write(&path, &bytes))
        .await
        .map_err(|_| "Save task was interrupted.".to_owned())?
        .map_err(|e| format!("Could not write file: {e}"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_suggested_filenames() {
        assert_eq!(sanitize_suggested_name(Some("report.csv")), "report.csv");
        assert_eq!(sanitize_suggested_name(Some("../etc/passwd")), "download");
        assert_eq!(sanitize_suggested_name(Some("a/b\\c.txt")), "abc.txt");
        assert_eq!(sanitize_suggested_name(None), "download");
        assert_eq!(sanitize_suggested_name(Some("   ")), "download");
    }
}
