//! MV3 Chrome Extension manager with unpacked, `.crx`, and one-click Chrome Web Store installs.
//!
//! Extensions are installed per-profile under:
//! `<data folder>/profiles/<profile_id>/misty-extensions/<extension_id>/`
//! and persisted in `<profile_dir>/extensions.json`.

use base64::Engine;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use url::Url;

/// Chrome Web Store CRX3 download endpoint (uses CEF's Chromium 158 major version).
const CHROME_WEB_STORE_CRX_URL: &str = "https://clients2.google.com/service/update2/crx";
const CHROMIUM_PROD_VERSION: &str = "158.0.0.0";
/// A package past this size is refused before it is unpacked.
const MAX_PACKAGE: u64 = 256 * 1024 * 1024;
const MAX_UNPACKED: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledExtension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub manifest_version: u32,
    pub enabled: bool,
    pub pinned: bool,
    pub install_path: PathBuf,
    pub source: ExtensionSource,
    pub popup_path: Option<String>,
    pub icon_path: Option<String>,
    pub options_path: Option<String>,
    pub badge_text: Option<String>,
    pub permissions: Vec<String>,
    pub host_permissions: Vec<String>,
    pub installed_at: DateTime<Utc>,
}

impl InstalledExtension {
    pub fn files_ready(&self) -> bool {
        extension_ready(&self.install_path)
    }

    pub fn has_action(&self) -> bool {
        read_manifest(&self.install_path).is_ok_and(|m| {
            ["action", "browser_action"]
                .iter()
                .any(|key| m.get(*key).is_some_and(|v| v.is_object()))
        })
    }

    /// Full `chrome-extension://<id>/<popup_path>` URL if the extension defines an action popup.
    pub fn popup_url(&self) -> Option<String> {
        self.popup_path.as_ref().map(|p| {
            let trimmed = p.trim_start_matches('/');
            format!("chrome-extension://{}/{trimmed}", self.id)
        })
    }

    /// Full `chrome-extension://<id>/<options_path>` URL if the extension defines an options page.
    pub fn options_url(&self) -> Option<String> {
        self.options_path.as_ref().map(|p| {
            let trimmed = p.trim_start_matches('/');
            format!("chrome-extension://{}/{trimmed}", self.id)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExtensionSource {
    ChromeWebStore { store_id: String },
    CrxFile,
    Unpacked,
}

#[derive(Debug, Deserialize)]
struct RawManifest {
    name: Option<String>,
    version: Option<String>,
    description: Option<String>,
    manifest_version: Option<u32>,
    permissions: Option<Vec<String>>,
    host_permissions: Option<Vec<String>>,
    content_scripts: Option<Vec<RawContentScript>>,
    action: Option<RawAction>,
    browser_action: Option<RawAction>,
    icons: Option<HashMap<String, String>>,
    options_page: Option<String>,
    options_ui: Option<RawOptionsUi>,
}

#[derive(Debug, Deserialize)]
struct RawAction {
    default_popup: Option<String>,
    default_icon: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct RawContentScript {
    matches: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct RawOptionsUi {
    page: Option<String>,
}

pub struct ExtensionManager {
    profiles_root: PathBuf,
    cache: Mutex<HashMap<String, Vec<InstalledExtension>>>,
    running: Mutex<HashMap<PathBuf, DateTime<Utc>>>,
    actions: Mutex<HashMap<String, ActionKey>>,
    icons: Mutex<HashMap<PathBuf, (DateTime<Utc>, String)>>,
}

impl ExtensionManager {
    pub fn new(profiles_root: PathBuf) -> Self {
        Self {
            profiles_root,
            cache: Mutex::new(HashMap::new()),
            running: Mutex::new(HashMap::new()),
            actions: Mutex::new(HashMap::new()),
            icons: Mutex::new(HashMap::new()),
        }
    }

    /// Parse a 32-character Chrome Web Store extension ID (`a`–`p`) from either a bare ID
    /// or a Chrome Web Store URL (`https://chromewebstore.google.com/detail/.../<id>` or
    /// `https://chrome.google.com/webstore/detail/.../<id>`).
    pub fn parse_web_store_id(input: &str) -> Result<String, String> {
        let trimmed = input.trim();
        if is_chrome_extension_id(trimmed) {
            return Ok(trimmed.to_ascii_lowercase());
        }
        let url = Url::parse(trimmed).map_err(|_| {
            "Enter a valid Chrome Web Store URL or 32-character extension ID.".to_owned()
        })?;
        let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
        if host != "chromewebstore.google.com" && host != "chrome.google.com" {
            return Err(
                "URL must be from chromewebstore.google.com or chrome.google.com.".to_owned(),
            );
        }
        if let Some(segments) = url.path_segments() {
            for seg in segments.rev() {
                if is_chrome_extension_id(seg) {
                    return Ok(seg.to_ascii_lowercase());
                }
            }
        }
        Err("Could not find a 32-character Chrome extension ID in that URL.".to_owned())
    }

    /// Build the official Google CRX3 download URL for one-click Chrome Web Store installs.
    pub fn web_store_crx_url(extension_id: &str) -> Result<String, String> {
        let id = Self::parse_web_store_id(extension_id)?;
        Ok(format!(
            "{CHROME_WEB_STORE_CRX_URL}?response=redirect&prod=chromecrx&prodchannel=stable&prodversion={CHROMIUM_PROD_VERSION}&acceptformat=crx3&x=id%3D{id}%26uc"
        ))
    }

    /// One-click install from the Chrome Web Store by URL or 32-character extension ID.
    pub async fn install_from_web_store(
        self: &Arc<Self>,
        profile_id: &str,
        id_or_url: &str,
    ) -> Result<InstalledExtension, String> {
        let store_id = Self::parse_web_store_id(id_or_url)?;
        let download_url = Self::web_store_crx_url(&store_id)?;

        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            .read_timeout(std::time::Duration::from_secs(30))
            .user_agent(format!(
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{CHROMIUM_PROD_VERSION} Safari/537.36"
            ))
            .build()
            .map_err(|e| format!("failed to build HTTP client: {e}"))?;

        let mut response = client.get(&download_url).send().await.map_err(|e| {
            format!("failed to download extension `{store_id}` from Chrome Web Store: {e}")
        })?;

        if response.status().as_u16() == 204 || !response.status().is_success() {
            return Err(format!(
                "Chrome Web Store could not deliver CRX for `{store_id}` (HTTP {}). Ensure it is a public MV3 extension.",
                response.status()
            ));
        }

        if response
            .content_length()
            .is_some_and(|size| size > MAX_PACKAGE)
        {
            return Err("This extension is too large.".to_owned());
        }
        let mut crx_bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| format!("failed to read extension archive: {e}"))?
        {
            if chunk.len() > MAX_PACKAGE as usize - crx_bytes.len() {
                return Err("This extension is too large.".to_owned());
            }
            crx_bytes.extend_from_slice(&chunk);
        }

        let manager = Arc::clone(self);
        let profile = profile_id.to_owned();
        tokio::task::spawn_blocking(move || {
            let source = ExtensionSource::ChromeWebStore {
                store_id: store_id.clone(),
            };
            manager.install_crx_bytes(&profile, &store_id, &crx_bytes, source)
        })
        .await
        .map_err(|e| format!("Extension installer stopped: {e}"))?
    }

    /// Install a Web Store package. It stays off until the person agrees to what it can do.
    pub fn install_crx_bytes(
        &self,
        profile_id: &str,
        extension_id: &str,
        crx_bytes: &[u8],
        source: ExtensionSource,
    ) -> Result<InstalledExtension, String> {
        let package = crate::crx::verify(crx_bytes, extension_id)?;
        self.install_zip(profile_id, extension_id, package.zip, &package.key, source)
    }

    fn install_zip(
        &self,
        profile_id: &str,
        extension_id: &str,
        zip: &[u8],
        key: &[u8],
        source: ExtensionSource,
    ) -> Result<InstalledExtension, String> {
        let ext_dir = self.extension_dir(profile_id, extension_id)?;
        let parent = ext_dir.parent().ok_or("Invalid extension folder.")?;
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create extension dir: {e}"))?;
        let staged = parent.join(format!(".{extension_id}-{}", uuid::Uuid::new_v4().simple()));
        let placed = extract_zip_safely(zip, &staged)
            .and_then(|()| keep_key(&staged, key))
            .and_then(|()| require_current_manifest(&staged))
            .and_then(|()| {
                if ext_dir.exists() {
                    std::fs::remove_dir_all(&ext_dir)
                        .map_err(|e| format!("failed to replace the extension: {e}"))?;
                }
                std::fs::rename(&staged, &ext_dir)
                    .map_err(|e| format!("failed to place the extension: {e}"))
            });
        if let Err(error) = placed {
            let _ = std::fs::remove_dir_all(&staged);
            return Err(error);
        }
        let mut ext = self.parse_installed_dir(extension_id, &ext_dir, source)?;
        ext.enabled = false;
        self.register_extension(profile_id, ext.clone())?;
        Ok(ext)
    }

    /// Install an extension from an unpacked local directory containing `manifest.json`.
    pub fn install_unpacked(
        &self,
        profile_id: &str,
        source_dir: &Path,
    ) -> Result<InstalledExtension, String> {
        if !source_dir.is_dir() {
            return Err(format!(
                "Extension directory does not exist: {}",
                source_dir.display()
            ));
        }
        if !source_dir.join("manifest.json").is_file() {
            return Err("Selected folder does not contain a `manifest.json`.".to_owned());
        }
        require_current_manifest(source_dir)?;
        let ext_id = match manifest_key(source_dir) {
            Some(key) => crate::crx::id_of(&key),
            None => crate::crx::id_of(&unpacked_key(source_dir)),
        };
        let dest_dir = self.extension_dir(profile_id, &ext_id)?;
        if dest_dir.exists() {
            std::fs::remove_dir_all(&dest_dir)
                .map_err(|e| format!("failed to replace unpacked extension dir: {e}"))?;
        }
        copy_dir_recursive(source_dir, &dest_dir)?;

        if manifest_key(&dest_dir).is_none() {
            keep_key(&dest_dir, &unpacked_key(source_dir))?;
        }
        let mut ext = self.parse_installed_dir(&ext_id, &dest_dir, ExtensionSource::Unpacked)?;
        ext.enabled = false;
        self.register_extension(profile_id, ext.clone())?;
        Ok(ext)
    }

    pub fn list(&self, profile_id: &str) -> Vec<InstalledExtension> {
        if let Ok(cache) = self.cache.lock() {
            if let Some(list) = cache.get(profile_id) {
                return list.clone();
            }
        }
        let loaded = self.load_registry(profile_id).unwrap_or_default();
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(profile_id.to_owned(), loaded.clone());
        }
        loaded
    }

    pub fn set_enabled(
        &self,
        profile_id: &str,
        extension_id: &str,
        enabled: bool,
    ) -> Result<InstalledExtension, String> {
        let mut list = self.list(profile_id);
        let entry = list
            .iter_mut()
            .find(|e| e.id == extension_id)
            .ok_or_else(|| format!("Extension `{extension_id}` is not installed."))?;
        entry.enabled = enabled;
        let updated = entry.clone();
        self.save_registry(profile_id, &list)?;
        Ok(updated)
    }

    pub fn set_pinned(
        &self,
        profile_id: &str,
        extension_id: &str,
        pinned: bool,
    ) -> Result<InstalledExtension, String> {
        let mut list = self.list(profile_id);
        let entry = list
            .iter_mut()
            .find(|e| e.id == extension_id)
            .ok_or_else(|| format!("Extension `{extension_id}` is not installed."))?;
        entry.pinned = pinned;
        let updated = entry.clone();
        self.save_registry(profile_id, &list)?;
        Ok(updated)
    }

    pub fn uninstall(&self, profile_id: &str, extension_id: &str) -> Result<(), String> {
        let mut list = self.list(profile_id);
        let before = list.len();
        list.retain(|e| e.id != extension_id);
        if list.len() == before {
            return Err(format!("Extension `{extension_id}` is not installed."));
        }
        let ext_dir = self.extension_dir(profile_id, extension_id)?;
        if ext_dir.exists() {
            std::fs::remove_dir_all(&ext_dir)
                .map_err(|e| format!("Failed to remove the extension: {e}"))?;
        }
        if let Ok(mut icons) = self.icons.lock() {
            icons.remove(&ext_dir);
        }
        self.save_registry(profile_id, &list)?;
        Ok(())
    }

    /// Whose extensions run. Chromium takes them at launch for every profile on disk, so only
    /// one person's load at a time.
    pub fn owner(&self) -> Option<String> {
        std::fs::read_to_string(self.profiles_root.join("extensions-owner"))
            .ok()
            .and_then(|id| crate::profile::ProfileRegistry::validate_id(&id).ok())
    }

    pub fn set_owner(&self, profile_id: &str) -> Result<(), String> {
        let id = crate::profile::ProfileRegistry::validate_id(profile_id)?;
        if self.owner().as_deref() == Some(id.as_str()) {
            return Ok(());
        }
        std::fs::write(self.profiles_root.join("extensions-owner"), id)
            .map_err(|e| format!("failed to keep the extensions' owner: {e}"))
    }

    /// Hands Chromium's launch the extensions it should load, and remembers which they were.
    pub fn take_for_launch(&self) -> Vec<PathBuf> {
        let Some(owner) = self.owner() else {
            return Vec::new();
        };
        let running: Vec<_> = self
            .list(&owner)
            .into_iter()
            .filter(|e| e.enabled && extension_ready(&e.install_path))
            .collect();
        let mut taken = Vec::new();
        let mut actions = HashMap::new();
        for extension in running.iter().filter(|e| e.has_action()) {
            if let Some(key) = keep_action_key(&extension.install_path, &mut taken) {
                actions.insert(extension.id.clone(), key);
            }
        }
        if let Ok(mut slot) = self.actions.lock() {
            *slot = actions;
        }
        let paths = running.iter().map(|e| e.install_path.clone()).collect();
        if let Ok(mut slot) = self.running.lock() {
            *slot = running
                .into_iter()
                .map(|e| (e.install_path, e.installed_at))
                .collect();
        }
        paths
    }

    /// The shortcut that opens this extension's popup, or runs it if it has none.
    pub fn action_key(&self, extension_id: &str) -> Option<ActionKey> {
        self.actions.lock().ok()?.get(extension_id).cloned()
    }

    pub fn is_running(&self, extension: &InstalledExtension) -> bool {
        self.running.lock().is_ok_and(|running| {
            running
                .get(&extension.install_path)
                .is_some_and(|installed| *installed == extension.installed_at)
        })
    }

    /// The extension's own icon as a data address, for Misty's menus.
    pub fn icon(&self, extension: &InstalledExtension) -> Option<String> {
        if let Ok(icons) = self.icons.lock() {
            if let Some((installed, icon)) = icons.get(&extension.install_path) {
                if *installed == extension.installed_at {
                    return Some(icon.clone());
                }
            }
        }
        let path = extension.icon_path.as_deref()?.trim_start_matches('/');
        let root = extension.install_path.canonicalize().ok()?;
        let file = root.join(path).canonicalize().ok()?;
        if !file.starts_with(&root) || std::fs::metadata(&file).ok()?.len() > 512 * 1024 {
            return None;
        }
        let kind = match file.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "png" => "png",
            "jpg" | "jpeg" => "jpeg",
            "webp" => "webp",
            "svg" => "svg+xml",
            _ => return None,
        };
        let body = base64::engine::general_purpose::STANDARD.encode(std::fs::read(file).ok()?);
        let icon = format!("data:image/{kind};base64,{body}");
        if let Ok(mut icons) = self.icons.lock() {
            icons.insert(
                extension.install_path.clone(),
                (extension.installed_at, icon.clone()),
            );
        }
        Some(icon)
    }

    fn extension_dir(&self, profile_id: &str, extension_id: &str) -> Result<PathBuf, String> {
        let safe_profile = crate::profile::ProfileRegistry::validate_id(profile_id)?;
        if !extension_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || extension_id.is_empty()
            || extension_id.len() > 64
        {
            return Err("Invalid extension ID.".to_owned());
        }
        Ok(self
            .profiles_root
            .join(safe_profile)
            .join("misty-extensions")
            .join(extension_id))
    }

    fn registry_path(&self, profile_id: &str) -> Result<PathBuf, String> {
        let safe_profile = crate::profile::ProfileRegistry::validate_id(profile_id)?;
        Ok(self
            .profiles_root
            .join(safe_profile)
            .join("extensions.json"))
    }

    fn load_registry(&self, profile_id: &str) -> Result<Vec<InstalledExtension>, String> {
        let path = self.registry_path(profile_id)?;
        if !path.is_file() {
            return Ok(Vec::new());
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("failed to read extensions registry: {e}"))?;
        let mut list: Vec<InstalledExtension> = serde_json::from_str(&text)
            .map_err(|e| format!("failed to parse extensions registry: {e}"))?;
        // On case-insensitive volumes "extensions" aliases Chromium's managed
        // "Extensions". Copy only our registered unpacked installs. Never
        // rename or delete anything from Chromium's directory.
        for ext in &mut list {
            let Ok(dest) = self.extension_dir(profile_id, &ext.id) else {
                continue;
            };
            let legacy = self
                .profiles_root
                .join(profile_id)
                .join("extensions")
                .join(&ext.id);
            if !ext.install_path.starts_with(&self.profiles_root) {
                let within = |folder| Path::new(profile_id).join(folder).join(&ext.id);
                if ext.install_path.ends_with(within("misty-extensions")) {
                    ext.install_path = dest.clone();
                } else if ext.install_path.ends_with(within("extensions")) {
                    ext.install_path = legacy.clone();
                }
            }
            if ext.install_path != legacy || legacy.is_symlink() {
                continue;
            }
            if !dest.exists() && extension_ready(&legacy) {
                let stage = dest.with_file_name(format!(".migration-{}", uuid::Uuid::new_v4()));
                if copy_dir_recursive(&legacy, &stage).is_ok() && extension_ready(&stage) {
                    let _ = std::fs::rename(&stage, &dest);
                }
                let _ = std::fs::remove_dir_all(stage);
            }
            // Resolve old records on read. The next registry mutation persists
            // the new paths without writing from a concurrent list operation.
            if extension_ready(&dest) {
                ext.install_path = dest;
            }
        }
        Ok(list)
    }

    fn save_registry(&self, profile_id: &str, list: &[InstalledExtension]) -> Result<(), String> {
        let path = self.registry_path(profile_id)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create profile dir: {e}"))?;
        }
        let body = serde_json::to_string_pretty(list)
            .map_err(|e| format!("failed to serialize extensions registry: {e}"))?;
        std::fs::write(&path, body)
            .map_err(|e| format!("failed to write extensions registry: {e}"))?;
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(profile_id.to_owned(), list.to_vec());
        }
        Ok(())
    }

    fn register_extension(&self, profile_id: &str, ext: InstalledExtension) -> Result<(), String> {
        let mut list = self.list(profile_id);
        list.retain(|existing| existing.id != ext.id);
        list.push(ext);
        self.save_registry(profile_id, &list)
    }

    fn parse_installed_dir(
        &self,
        id: &str,
        dir: &Path,
        source: ExtensionSource,
    ) -> Result<InstalledExtension, String> {
        let manifest_path = dir.join("manifest.json");
        let raw = std::fs::read_to_string(&manifest_path)
            .map_err(|e| format!("failed to read manifest.json: {e}"))?;
        let manifest: RawManifest =
            serde_json::from_str(&raw).map_err(|e| format!("invalid manifest.json: {e}"))?;

        let raw_name = manifest.name.unwrap_or_else(|| id.to_owned());
        let name = resolve_i18n_message(dir, &raw_name);
        let raw_desc = manifest.description.unwrap_or_default();
        let description = resolve_i18n_message(dir, &raw_desc);
        let version = manifest.version.unwrap_or_else(|| "0.0.0".to_owned());
        let manifest_version = manifest.manifest_version.unwrap_or(3);

        let action = manifest.action.or(manifest.browser_action);
        let popup_path = action.as_ref().and_then(|a| a.default_popup.clone());
        let icon_path = action
            .as_ref()
            .and_then(|a| a.default_icon.as_ref())
            .and_then(pick_best_icon)
            .or_else(|| manifest.icons.as_ref().and_then(pick_best_icon_map));
        let options_path = manifest
            .options_page
            .or_else(|| manifest.options_ui.and_then(|o| o.page));

        // A script it runs on a site can read that site, whether or not it asks for it apart.
        let mut reach = manifest.host_permissions.unwrap_or_default();
        for script in manifest.content_scripts.unwrap_or_default() {
            reach.extend(script.matches.unwrap_or_default());
        }
        reach.sort();
        reach.dedup();

        Ok(InstalledExtension {
            id: id.to_owned(),
            name,
            version,
            description,
            manifest_version,
            enabled: true,
            pinned: false,
            install_path: dir.to_path_buf(),
            source,
            popup_path,
            icon_path,
            options_path,
            badge_text: None,
            permissions: manifest.permissions.unwrap_or_default(),
            host_permissions: reach,
            installed_at: Utc::now(),
        })
    }
}

/// Returns true if `s` is a valid 32-character Chrome extension ID (`a`..=`p`).
pub fn is_chrome_extension_id(s: &str) -> bool {
    s.len() == 32
        && s.bytes()
            .all(|b| matches!(b.to_ascii_lowercase(), b'a'..=b'p'))
}

fn read_manifest(dir: &Path) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let text = std::fs::read_to_string(dir.join("manifest.json"))
        .map_err(|e| format!("failed to read manifest.json: {e}"))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("invalid manifest.json: {e}"))
}

fn manifest_key(dir: &Path) -> Option<Vec<u8>> {
    let manifest = read_manifest(dir).ok()?;
    let key = manifest.get("key")?.as_str()?;
    base64::engine::general_purpose::STANDARD.decode(key).ok()
}

/// Chromium takes the id of an unpacked extension from the key in its manifest.
fn keep_key(dir: &Path, key: &[u8]) -> Result<(), String> {
    let mut manifest = read_manifest(dir)?;
    let key = base64::engine::general_purpose::STANDARD.encode(key);
    manifest.insert("key".to_owned(), key.into());
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("manifest.json"), text)
        .map_err(|e| format!("failed to write manifest.json: {e}"))
}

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
    fn read(text: &str) -> Option<Self> {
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

/// Chrome opens an extension's popup from a toolbar Misty doesn't have, or from its shortcut. One
/// without a shortcut of its own gets one that nothing else uses.
fn keep_action_key(dir: &Path, taken: &mut Vec<ActionKey>) -> Option<ActionKey> {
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

fn require_current_manifest(dir: &Path) -> Result<(), String> {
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
fn extension_ready(dir: &Path) -> bool {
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
fn extract_zip_safely(zip_bytes: &[u8], dest: &Path) -> Result<(), String> {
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

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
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
fn unpacked_key(source: &Path) -> Vec<u8> {
    format!("misty-unpacked:{}", source.display()).into_bytes()
}

fn pick_best_icon(value: &serde_json::Value) -> Option<String> {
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

fn pick_best_icon_map(map: &HashMap<String, String>) -> Option<String> {
    map.iter()
        .max_by_key(|(k, _)| k.parse::<u32>().unwrap_or(0))
        .map(|(_, v)| v.clone())
}

/// Resolve Chrome `__MSG_<key>__` localized manifest strings from `_locales/en/messages.json`.
fn resolve_i18n_message(ext_dir: &Path, value: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_chrome_web_store_urls_and_ids() {
        let id = "cjpalhdlnbpafiamejdnhcphjbkeiagm";
        assert_eq!(ExtensionManager::parse_web_store_id(id).unwrap(), id);
        assert_eq!(
            ExtensionManager::parse_web_store_id(
                "https://chromewebstore.google.com/detail/ublock-origin/cjpalhdlnbpafiamejdnhcphjbkeiagm"
            )
            .unwrap(),
            id
        );
        assert!(ExtensionManager::parse_web_store_id(
            "https://evil.com/detail/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        )
        .is_err());
        assert!(ExtensionManager::parse_web_store_id("not-an-id").is_err());
    }

    #[test]
    fn installs_an_extension_and_loads_it_at_the_next_launch() {
        let tmp = tempfile::tempdir().unwrap();
        let mgr = ExtensionManager::new(tmp.path().to_path_buf());

        // Build a minimal valid ZIP containing an MV3 manifest.json (like 2048 popup)
        let mut zip_buf = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut zip_buf));
            let opts = zip::write::SimpleFileOptions::default();
            writer.start_file("manifest.json", opts).unwrap();
            writer
                .write_all(
                    br#"{
                      "manifest_version": 3,
                      "name": "2048 Game",
                      "version": "1.2.0",
                      "description": "Play 2048 in a popup",
                      "action": { "default_popup": "popup.html", "default_icon": { "48": "icon48.png" } },
                      "permissions": ["storage"]
                    }"#,
                )
                .unwrap();
            writer.start_file("popup.html", opts).unwrap();
            writer.write_all(b"<html><body>2048</body></html>").unwrap();
            writer.finish().unwrap();
        }

        let source = || ExtensionSource::ChromeWebStore {
            store_id: "store".into(),
        };
        let key = b"a public key";
        let id = crate::crx::id_of(key);
        assert!(mgr
            .install_crx_bytes("default", &id, &zip_buf, source())
            .is_err());

        let installed = mgr
            .install_zip("default", &id, &zip_buf, key, source())
            .unwrap();
        assert_eq!(installed.name, "2048 Game");
        assert_eq!(
            installed.popup_url(),
            Some(format!("chrome-extension://{id}/popup.html"))
        );
        assert_eq!(manifest_key(&installed.install_path).unwrap(), key);

        mgr.set_owner("default").unwrap();
        assert!(
            mgr.take_for_launch().is_empty(),
            "off until the person agrees"
        );
        mgr.set_enabled("default", &id, true).unwrap();
        assert!(!mgr.is_running(&installed), "needs a restart first");
        assert_eq!(mgr.take_for_launch(), [installed.install_path.clone()]);
        assert!(mgr.is_running(&installed));
        let mut other = installed.clone();
        other.install_path = tmp.path().join("another-profile").join(&id);
        assert!(!mgr.is_running(&other));
        let mut replacement = installed.clone();
        replacement.installed_at += chrono::Duration::seconds(1);
        assert!(!mgr.is_running(&replacement));

        mgr.uninstall("default", &id).unwrap();
        assert!(mgr.list("default").is_empty());
        assert!(!installed.install_path.exists());
    }

    #[test]
    fn migrates_registered_actions_without_touching_chromium_storage() {
        let tmp = tempfile::tempdir().unwrap();
        let manager = ExtensionManager::new(tmp.path().into());
        let legacy = tmp.path().join("default/extensions/game");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("manifest.json"), br#"{"manifest_version":3,"name":"Game","version":"1","action":{},"background":{"service_worker":"game.js"}}"#).unwrap();
        let game = manager
            .parse_installed_dir("game", &legacy, ExtensionSource::Unpacked)
            .unwrap();
        assert!(game.has_action());
        assert!(!game.files_ready());
        std::fs::write(legacy.join("game.js"), "").unwrap();
        manager.save_registry("default", &[game]).unwrap();
        let fresh = ExtensionManager::new(tmp.path().into());
        let migrated = fresh.list("default").remove(0);
        assert_eq!(
            migrated.install_path,
            tmp.path().join("default/misty-extensions/game")
        );
        assert!(migrated.files_ready());
        fresh.uninstall("default", "game").unwrap();
        assert!(legacy.join("game.js").exists());
        assert!(!migrated.files_ready());
    }

    #[test]
    fn an_unpacked_extension_keeps_its_id_and_old_ones_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let mgr = ExtensionManager::new(tmp.path().join("profiles"));
        let source = tmp.path().join("mine");
        std::fs::create_dir_all(&source).unwrap();
        let write = |version: u32| {
            let text = format!(r#"{{"manifest_version":{version},"name":"Mine","version":"1"}}"#);
            std::fs::write(source.join("manifest.json"), text).unwrap();
        };
        write(3);
        let first = mgr.install_unpacked("default", &source).unwrap();
        let second = mgr.install_unpacked("default", &source).unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(
            crate::crx::id_of(&manifest_key(&first.install_path).unwrap()),
            first.id
        );
        assert_eq!(mgr.list("default").len(), 1);
        write(2);
        assert!(mgr.install_unpacked("default", &source).is_err());
    }

    #[test]
    fn every_extension_gets_a_shortcut_for_its_popup() {
        let write = |manifest: &str| {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("manifest.json"), manifest).unwrap();
            dir
        };
        let mut taken = Vec::new();
        let own = write(
            r#"{"commands":{"_execute_action":{"suggested_key":{"default":"Ctrl+Shift+Y"}}}}"#,
        );
        let key = keep_action_key(own.path(), &mut taken).unwrap();
        assert_eq!((key.letter, key.code), ('y', 16));
        assert_eq!(key.modifiers, 1 << 20 | 1 << 17);
        let first = keep_action_key(write("{}").path(), &mut taken).unwrap();
        let second = keep_action_key(write("{}").path(), &mut taken).unwrap();
        assert_ne!(first, second);
        let same = keep_action_key(own.path(), &mut taken).unwrap();
        assert_ne!(same, key);
    }
}
