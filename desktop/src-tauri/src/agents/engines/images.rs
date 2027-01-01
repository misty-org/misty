use base64::Engine as _;
pub(crate) use misty_agents::starts::images::*;
use std::path::PathBuf;
const PASTED_IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

fn store_image_bytes(bytes: &[u8], ext: &str) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("empty image payload".to_string());
    }
    if bytes.len() > MAX_PASTED_IMAGE_BYTES {
        return Err("pasted image exceeds 8MB".to_string());
    }
    let dir = pasted_images_dir();
    misty_core::files::fs::create_dir_all(&dir)
        .map_err(|e| format!("create pasted image dir: {e}"))?;
    let path = dir.join(format!("paste-{}.{}", uuid::Uuid::new_v4(), ext));
    misty_core::files::fs::write(&path, bytes).map_err(|e| format!("write pasted image: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

pub fn save_pasted_image(data_base64: String, extension: String) -> Result<String, String> {
    let ext = extension.trim().to_ascii_lowercase();
    if !PASTED_IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        return Err(format!("unsupported image extension: {ext}"));
    }
    let clean: String = data_base64.chars().filter(|c| !c.is_whitespace()).collect();
    if !base64_fits_limit(clean.len()) {
        return Err("pasted image exceeds 8MB".to_string());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(clean.as_bytes())
        .map_err(|_| "invalid base64 payload".to_string())?;
    store_image_bytes(&bytes, &ext)
}

/// Deletes the pictures of messages that are over.
pub(super) fn sweep_pasted_images(keep: &[PathBuf]) {
    let dir = pasted_images_dir();
    if let Ok(entries) = misty_core::files::fs::read_dir(&dir) {
        for path in entries.flatten().map(|entry| entry.path()) {
            if !keep.contains(&path) {
                let _ = misty_core::files::fs::remove_file(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

    #[test]
    fn round_trips_png_to_pasted_images_dir() {
        let path = save_pasted_image(PNG_B64.to_string(), "png".to_string()).unwrap();
        let written = std::fs::read(&path).unwrap();
        assert_eq!(
            written,
            base64::engine::general_purpose::STANDARD
                .decode(PNG_B64)
                .unwrap()
        );
        assert!(path.contains("pasted-images"));
        assert!(path.ends_with(".png"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejects_unknown_extension() {
        assert!(save_pasted_image(PNG_B64.to_string(), "exe".to_string()).is_err());
    }

    #[test]
    fn rejects_garbage_base64_and_empty_payload() {
        assert!(save_pasted_image("!!!not-base64!!!".to_string(), "png".to_string()).is_err());
        assert!(save_pasted_image(String::new(), "png".to_string()).is_err());
    }
}

#[cfg(test)]
#[path = "images_load_tests.rs"]
mod load_tests;
