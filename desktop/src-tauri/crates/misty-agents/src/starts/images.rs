use base64::Engine as _;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const MAX_PASTED_IMAGE_BYTES: usize = 8 * 1024 * 1024;

pub fn pasted_images_dir() -> PathBuf {
    crate::starts::config::engine_support::paths::app_home().join("pasted-images")
}

pub fn base64_fits_limit(clean_len: usize) -> bool {
    clean_len <= MAX_PASTED_IMAGE_BYTES / 3 * 4 + 8
}

pub fn absolutize_image_path(raw: &str, workspace: &Path) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("data:") {
        return None;
    }
    let path = PathBuf::from(trimmed.trim_start_matches("file://"));
    Some(if path.is_absolute() {
        path
    } else {
        workspace.join(path)
    })
}

pub fn load_image(raw: &str, workspace: &Path) -> Result<(String, String), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("empty image reference".to_string());
    }
    if let Some(rest) = trimmed.strip_prefix("data:") {
        let (meta, payload) = rest
            .split_once(',')
            .ok_or_else(|| "malformed data url".to_string())?;
        let mime = meta.strip_suffix(";base64").unwrap_or("image/png");
        let clean: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
        if clean.is_empty() {
            return Err("empty data url payload".to_string());
        }
        if !base64_fits_limit(clean.len()) {
            return Err("image data url exceeds 8MB".to_string());
        }
        base64::engine::general_purpose::STANDARD
            .decode(clean.as_bytes())
            .map_err(|_| "invalid base64 payload".to_string())?;
        return Ok((mime.to_string(), clean));
    }
    let Some(path) = absolutize_image_path(trimmed, workspace) else {
        return Err("empty image reference".to_string());
    };
    let resolved = crate::starts::config::engine_support::files::canonicalize_lenient(&path)?;
    let workspace_ok =
        crate::starts::config::engine_support::files::canonicalize_lenient(workspace)
            .map(|root| resolved.starts_with(root))
            .unwrap_or(false);
    let pasted_ok =
        crate::starts::config::engine_support::files::canonicalize_lenient(&pasted_images_dir())
            .map(|root| resolved.starts_with(root))
            .unwrap_or(false);
    if !workspace_ok && !pasted_ok {
        return Err(format!(
            "image is outside the workspace and pasted-images sandbox: {}",
            path.display()
        ));
    }
    let bytes = read_image_file(&resolved)?;
    let mime = match resolved
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => "image/png",
    };
    Ok((
        mime.to_string(),
        base64::engine::general_purpose::STANDARD.encode(bytes),
    ))
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads an image the person attached from their project folder, which may not be linked"
)]
pub fn read_image_file(resolved: &Path) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(resolved)
        .map_err(|e| format!("stat image {}: {e}", resolved.display()))?;
    if meta.len() > 8 * 1024 * 1024 {
        return Err(format!("image {} exceeds 8MB", resolved.display()));
    }
    std::fs::read(resolved).map_err(|e| format!("read image {}: {e}", resolved.display()))
}

pub fn claude_stdin_message(
    prompt: &str,
    images: &[String],
    workspace: &Path,
) -> Result<String, String> {
    let mut content: Vec<Value> = Vec::new();
    for raw in images {
        let (mime, data) = load_image(raw, workspace)?;
        content.push(json!({
            "type": "image",
            "source": { "type": "base64", "media_type": mime, "data": data }
        }));
    }
    if !prompt.trim().is_empty() {
        content.push(json!({ "type": "text", "text": prompt }));
    }
    let message = json!({
        "type": "user",
        "message": { "role": "user", "content": content }
    });
    serde_json::to_string(&message).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod tests;
