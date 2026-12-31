//! Pictures a step shows. They are kept in the one folder the window may load them from.
#![allow(
    clippy::disallowed_methods,
    reason = "reads a picture the agent itself opened, to show the same one to its owner"
)]

use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde_json::Value;

const MOST: usize = 4;
const MOST_BYTES: usize = 8 * 1024 * 1024;

pub(crate) fn folder() -> Option<PathBuf> {
    misty_core::files::paths::misty_shared_dir("engines").map(|dir| dir.join("step-pictures"))
}

fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
        Some("webp")
    } else {
        None
    }
}

/// `name` is the agent's, the thread's and the step's, so the same step always writes the same file.
fn keep(folder: &Path, name: &str, index: usize, bytes: &[u8]) -> Option<String> {
    let kind = kind_of(bytes)?;
    if bytes.len() > MOST_BYTES {
        return None;
    }
    misty_core::files::fs::create_dir_all(folder).ok()?;
    let name = crate::engine::ids::native_key(name);
    let path = folder.join(format!("{name}-{index}.{kind}"));
    misty_core::files::fs::write(&path, bytes).ok()?;
    Some(path.to_string_lossy().into_owned())
}

/// A copy of a picture the agent looked at. None for anything that isn't one.
pub(crate) fn viewed(folder: &Path, name: &str, path: &str) -> Option<String> {
    let size = std::fs::metadata(path)
        .ok()
        .filter(|file| file.is_file())?
        .len();
    if size > MOST_BYTES as u64 {
        return None;
    }
    keep(folder, name, 0, &std::fs::read(path).ok()?)
}

fn decoded(data: &str) -> Option<Vec<u8>> {
    if data.len() > MOST_BYTES / 3 * 4 + 1024 {
        return None;
    }
    let clean: String = data.chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD.decode(clean).ok()
}

/// The pictures in a tool's answer, each a data address or the block an MCP server sends.
pub(crate) fn answered(folder: Option<&Path>, name: &str, parts: &[Value]) -> Vec<String> {
    let Some(folder) = folder else {
        return Vec::new();
    };
    parts
        .iter()
        .filter_map(|part| match part["type"].as_str()? {
            "image" => part["data"]
                .as_str()
                .or_else(|| part["source"]["data"].as_str()),
            "inputImage" => {
                let (head, data) = part["imageUrl"].as_str()?.split_once(',')?;
                (head.starts_with("data:image/") && head.ends_with(";base64")).then_some(data)
            }
            _ => None,
        })
        .take(MOST)
        .enumerate()
        .filter_map(|(index, data)| keep(folder, name, index, &decoded(data)?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_real_pictures_are_kept() {
        assert_eq!(kind_of(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(kind_of(b"RIFF\0\0\0\0WEBPrest"), Some("webp"));
        assert_eq!(kind_of(b"password=1"), None);
        assert_eq!(kind_of(b""), None);
    }

    #[test]
    fn nothing_is_written_without_a_folder() {
        let parts = [json!({ "type": "image", "mimeType": "image/png", "data": "iVBORw0KGgo=" })];
        assert!(answered(None, "item", &parts).is_empty());
    }
}
