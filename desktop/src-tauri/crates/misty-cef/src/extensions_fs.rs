#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "misty-cef is a standalone browser engine crate that manages unpacked Chrome extension files strictly inside Misty's own profile extension directories with zip-slip validation"
)]
//! Filesystem, archive extraction, manifest parsing, and shortcut helpers for `extensions`.

use base64::Engine;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Component, Path};

/// A package past this size is refused before it is unpacked.
pub(crate) const MAX_PACKAGE: u64 = 256 * 1024 * 1024;
pub(crate) const MAX_UNPACKED: u64 = 1024 * 1024 * 1024;

/// A key with its modifiers, as macOS names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionKey {
    pub letter: char,
    pub code: u16,
    pub modifiers: usize,
}

const KEYS: [(char, u16); 36] = [
    ('A', 0),
    ('B', 11),
    ('C', 8),
    ('D', 2),
    ('E', 14),
    ('F', 3),
    ('G', 5),
    ('H', 4),
    ('I', 34),
    ('J', 38),
    ('K', 40),
    ('L', 37),
    ('M', 46),
    ('N', 45),
    ('O', 31),
    ('P', 35),
    ('Q', 12),
    ('R', 15),
    ('S', 1),
    ('T', 17),
    ('U', 32),
    ('V', 9),
    ('W', 13),
    ('X', 7),
    ('Y', 16),
    ('Z', 6),
    ('0', 29),
    ('1', 18),
    ('2', 19),
    ('3', 20),
    ('4', 21),
    ('5', 23),
    ('6', 22),
    ('7', 26),
    ('8', 28),
    ('9', 25),
];

impl ActionKey {
    /// Reads a manifest's `Command+Shift+Y`. On a Mac, Chrome takes `Ctrl` to mean Command.
    pub(crate) fn read(text: &str) -> Option<Self> {
        let mut modifiers = 0;
        let mut key = None;
        for part in text.split('+').map(str::trim) {
            match part {
                "Command" | "Ctrl" => modifiers |= 1 << 20,
                "MacCtrl" => modifiers |= 1 << 18,
                "Alt" | "Option" => modifiers |= 1 << 19,
                "Shift" => modifiers |= 1 << 17,
                _ => key = KEYS.iter().find(|(letter, _)| part == letter.to_string()),
            }
        }
        let (letter, code) = *key?;
        Some(Self {
            letter: letter.to_ascii_lowercase(),
            code,
            modifiers,
        })
    }
}

pub(crate) fn read_manifest(
    dir: &Path,
) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let text = std::fs::read_to_string(dir.join("manifest.json"))
        .map_err(|e| format!("failed to read manifest.json: {e}"))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("invalid manifest.json: {e}"))
}

pub(crate) fn manifest_key(dir: &Path) -> Option<Vec<u8>> {
    let manifest = read_manifest(dir).ok()?;
    let key = manifest.get("key")?.as_str()?;
    base64::engine::general_purpose::STANDARD.decode(key).ok()
}

/// Chromium takes the id of an unpacked extension from the key in its manifest.
pub(crate) fn keep_key(dir: &Path, key: &[u8]) -> Result<(), String> {
    let mut manifest = read_manifest(dir)?;
    let key = base64::engine::general_purpose::STANDARD.encode(key);
    manifest.insert("key".to_owned(), key.into());
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("manifest.json"), text)
        .map_err(|e| format!("failed to write manifest.json: {e}"))
}

/// Chrome opens an extension's popup from a toolbar Misty doesn't have, or from its shortcut. One
/// without a shortcut of its own gets one that nothing else uses.
pub(crate) fn keep_action_key(dir: &Path, taken: &mut Vec<ActionKey>) -> Option<ActionKey> {
    const ACTION: &str = "_execute_action";
    let mut manifest = read_manifest(dir).ok()?;
    let commands = manifest
        .entry("commands")
        .or_insert_with(|| serde_json::json!({}))
        .as_object_mut()?;
    let own = commands.get(ACTION).and_then(|command| {
        let keys = command.get("suggested_key")?;
        let text = keys.as_str().or_else(|| {
            keys.get("mac")
                .or_else(|| keys.get("default"))
                .and_then(|key| key.as_str())
        })?;
        ActionKey::read(text)
    });
    if let Some(key) = own.filter(|key| !taken.contains(key)) {
        taken.push(key.clone());
        return Some(key);
    }
    // Chrome refuses an extension that suggests more than four.
    let suggested = commands
        .iter()
        .filter(|(name, command)| *name != ACTION && command.get("suggested_key").is_some())
        .count();
    if suggested >= 4 {
        return None;
    }
    let (text, key) = KEYS.iter().find_map(|(letter, _)| {
        let text = format!("MacCtrl+Shift+{letter}");
        let key = ActionKey::read(&text)?;
        (!taken.contains(&key)).then_some((text, key))
    })?;
    let others = format!("Ctrl+Shift+{}", key.letter.to_ascii_uppercase());
    commands.insert(
        ACTION.to_owned(),
        serde_json::json!({ "suggested_key": { "default": others, "mac": text } }),
    );
    let text = serde_json::to_string_pretty(&manifest).ok()?;
    std::fs::write(dir.join("manifest.json"), text).ok()?;
    taken.push(key.clone());
    Some(key)
}

pub(crate) fn require_current_manifest(dir: &Path) -> Result<(), String> {
    match read_manifest(dir)?
        .get("manifest_version")
        .and_then(|v| v.as_u64())
    {
        Some(3) => Ok(()),
        _ => {
            Err("This extension is made for an older version of Chromium and can't run.".to_owned())
        }
    }
}

/// Checks that an unpacked extension still has its manifest and declared background entrypoints
/// on disk so Chromium does not abort with a startup error modal if files went missing.
pub(crate) fn extension_ready(dir: &Path) -> bool {
    let Ok(manifest) = read_manifest(dir) else {
        return false;
    };
    let Some(bg) = manifest.get("background").and_then(|v| v.as_object()) else {
        return true;
    };
    let exists = |rel: &str| {
        let trimmed = rel.trim_start_matches('/');
        !trimmed.is_empty() && dir.join(trimmed).is_file()
    };
    if let Some(worker) = bg.get("service_worker").and_then(|v| v.as_str()) {
        if !exists(worker) {
            return false;
        }
    }
    if let Some(page) = bg.get("page").and_then(|v| v.as_str()) {
        if !exists(page) {
            return false;
        }
    }
    if let Some(scripts) = bg.get("scripts").and_then(|v| v.as_array()) {
        if scripts
            .iter()
            .filter_map(|v| v.as_str())
            .any(|script| !exists(script))
        {
            return false;
        }
    }
    true
}

/// Safely extract a ZIP archive into `dest`, preventing Zip-Slip path traversal.
pub(crate) fn extract_zip_safely(zip_bytes: &[u8], dest: &Path) -> Result<(), String> {
    let reader = Cursor::new(zip_bytes);
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| format!("invalid extension zip payload: {e}"))?;
    let mut unpacked = 0u64;
    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| format!("failed to read zip entry {i}: {e}"))?;
        let Some(rel_path) = file.enclosed_name() else {
            return Err("Extension archive contains unsafe path traversal entry.".to_owned());
        };
        if rel_path.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return Err("Extension archive contains unsafe path component.".to_owned());
        }
        let out_path = dest.join(rel_path);
        if file.is_dir() {
            std::fs::create_dir_all(&out_path)
                .map_err(|e| format!("failed to create dir `{}`: {e}", out_path.display()))?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create parent dir: {e}"))?;
            }
            let left = MAX_UNPACKED.saturating_sub(unpacked);
            let mut output = std::fs::File::create(&out_path)
                .map_err(|e| format!("failed to create `{}`: {e}", out_path.display()))?;
            unpacked += std::io::copy(&mut (&mut file).take(left + 1), &mut output)
                .map_err(|e| format!("failed to extract `{}`: {e}", out_path.display()))?;
            if unpacked > MAX_UNPACKED {
                return Err("This extension is too large.".to_owned());
            }
        }
    }
    Ok(())
}

pub(crate) fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("failed to create dir: {e}"))?;
    for entry in std::fs::read_dir(src).map_err(|e| format!("failed to read dir: {e}"))? {
        let entry = entry.map_err(|e| format!("failed to inspect entry: {e}"))?;
        let ty = entry
            .file_type()
            .map_err(|e| format!("failed to inspect file type: {e}"))?;
        let dest_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dest_path)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), &dest_path)
                .map_err(|e| format!("failed to copy file: {e}"))?;
        }
    }
    Ok(())
}

/// A key of its own for an extension without one. Chromium's id for it is the key's hash, so it
/// keeps its id, and its data, each time the folder is added again.
pub(crate) fn unpacked_key(source: &Path) -> Vec<u8> {
    format!("misty-unpacked:{}", source.display()).into_bytes()
}

pub(crate) fn pick_best_icon(value: &serde_json::Value) -> Option<String> {
    if let Some(s) = value.as_str() {
        return Some(s.to_owned());
    }
    let map = value.as_object()?;
    let mut best: Option<(u32, String)> = None;
    for (k, v) in map {
        if let Some(path) = v.as_str() {
            let size = k.parse::<u32>().unwrap_or(0);
            if best.as_ref().is_none_or(|(b, _)| size >= *b) {
                best = Some((size, path.to_owned()));
            }
        }
    }
    best.map(|(_, p)| p)
}

pub(crate) fn pick_best_icon_map(map: &HashMap<String, String>) -> Option<String> {
    map.iter()
        .max_by_key(|(k, _)| k.parse::<u32>().unwrap_or(0))
        .map(|(_, v)| v.clone())
}

/// Resolve Chrome `__MSG_<key>__` localized manifest strings from `_locales/en/messages.json`.
pub(crate) fn resolve_i18n_message(ext_dir: &Path, value: &str) -> String {
    let Some(key) = value
        .strip_prefix("__MSG_")
        .and_then(|s| s.strip_suffix("__"))
    else {
        return value.to_owned();
    };
    let default = read_manifest(ext_dir)
        .ok()
        .and_then(|m| m.get("default_locale")?.as_str().map(str::to_owned));
    let locales = ["en", "en_US", "en_GB"].map(str::to_owned);
    for locale in locales
        .into_iter()
        .chain(default.filter(|l| !l.contains(['/', '\\', '.'])))
    {
        let msg_path = ext_dir.join("_locales").join(&locale).join("messages.json");
        if let Ok(text) = std::fs::read_to_string(msg_path) {
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(found) = parsed
                    .get(key)
                    .or_else(|| {
                        parsed.as_object().and_then(|obj| {
                            obj.iter()
                                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                                .map(|(_, v)| v)
                        })
                    })
                    .and_then(|entry| entry.get("message"))
                    .and_then(|m| m.as_str())
                {
                    return found.to_owned();
                }
            }
        }
    }
    value.to_owned()
}
