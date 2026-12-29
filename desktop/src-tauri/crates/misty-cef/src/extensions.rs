//! MV3 Chrome Extension manager with unpacked, `.crx`, and one-click Chrome Web Store installs.
//!
//! Extensions are installed per-profile under:
//! `<data folder>/profiles/<profile_id>/misty-extensions/<extension_id>/`
//! and persisted in `<profile_dir>/extensions.json`.
//!
//! Chrome extensions are strictly forbidden in `private-bot-*`, `private-openweb-*`,
//! `private-agents*`, and all other in-memory private profiles.

use base64::Engine;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use url::Url;

pub use crate::extensions_fs::ActionKey;
use crate::extensions_fs::{
    copy_dir_recursive, extension_ready, extract_zip_safely, keep_action_key, keep_key,
    manifest_key, pick_best_icon, pick_best_icon_map, read_manifest, require_current_manifest,
    resolve_i18n_message, unpacked_key, MAX_PACKAGE,
};

/// Chrome Web Store CRX3 download endpoint (uses CEF's Chromium 158 major version).
const CHROME_WEB_STORE_CRX_URL: &str = "https://clients2.google.com/service/update2/crx";
const CHROMIUM_PROD_VERSION: &str = "158.0.0.0";

/// Returns `true` ONLY for persistent human profiles. Strictly returns `false` for
/// `private-bot-*`, `private-openweb-*`, `private-agents*`, and any in-memory profile.
pub fn extensions_allowed_for_profile(profile_id: &str) -> bool {
    !crate::profile::in_memory(profile_id) && !crate::profile::is_bot_or_agent(profile_id)
}

fn require_extensions_allowed(profile_id: &str) -> Result<(), String> {
    if !extensions_allowed_for_profile(profile_id) {
        return Err(format!(
            "Chrome extensions are strictly disabled for private/Bot/agent profile `{profile_id}`."
        ));
    }
    Ok(())
}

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
        require_extensions_allowed(profile_id)?;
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
        require_extensions_allowed(profile_id)?;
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
        require_extensions_allowed(profile_id)?;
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
        require_extensions_allowed(profile_id)?;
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
        if !extensions_allowed_for_profile(profile_id) {
            return Vec::new();
        }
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
        require_extensions_allowed(profile_id)?;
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
        require_extensions_allowed(profile_id)?;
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
    /// one person's load at a time. Never returns a `private-bot-*` or `private-agents*` profile.
    pub fn owner(&self) -> Option<String> {
        std::fs::read_to_string(self.profiles_root.join("extensions-owner"))
            .ok()
            .and_then(|id| crate::profile::ProfileRegistry::validate_id(&id).ok())
            .filter(|id| extensions_allowed_for_profile(id))
    }

    pub fn set_owner(&self, profile_id: &str) -> Result<(), String> {
        let id = crate::profile::ProfileRegistry::validate_id(profile_id)?;
        require_extensions_allowed(&id)?;
        if self.owner().as_deref() == Some(id.as_str()) {
            return Ok(());
        }
        std::fs::write(self.profiles_root.join("extensions-owner"), id)
            .map_err(|e| format!("failed to keep the extensions' owner: {e}"))
    }

    /// Hands Chromium's launch the extensions it should load, and remembers which they were.
    /// Never loads extensions for `private-bot-*`, `private-openweb-*`, or `private-agents*`.
    pub fn take_for_launch(&self) -> Vec<PathBuf> {
        let Some(owner) = self.owner() else {
            return Vec::new();
        };
        if !extensions_allowed_for_profile(&owner) {
            return Vec::new();
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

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
    fn never_loads_or_installs_extensions_into_bot_or_agent_profiles() {
        let tmp = tempfile::tempdir().unwrap();
        let mgr = ExtensionManager::new(tmp.path().to_path_buf());
        let src = tmp.path().join("ext");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(
            src.join("manifest.json"),
            r#"{"manifest_version":3,"name":"Helper","version":"1"}"#,
        )
        .unwrap();

        for forbidden in [
            "private-bot-study",
            "private-openweb-run1",
            "private-agents",
            "private-agents-1234",
            "private-agents-chat-1234",
            "private-tabs-win1",
        ] {
            assert!(!extensions_allowed_for_profile(forbidden));
            assert!(mgr.set_owner(forbidden).is_err());
            assert!(mgr.install_unpacked(forbidden, &src).is_err());
            assert!(mgr.list(forbidden).is_empty());
        }

        // Even if extensions-owner file is tampered with on disk, take_for_launch returns empty.
        std::fs::write(tmp.path().join("extensions-owner"), "private-bot-study").unwrap();
        assert!(mgr.owner().is_none());
        assert!(mgr.take_for_launch().is_empty());
    }

    #[test]
    fn installs_an_extension_and_loads_it_at_the_next_launch() {
        let tmp = tempfile::tempdir().unwrap();
        let mgr = ExtensionManager::new(tmp.path().to_path_buf());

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
        assert!(mgr.take_for_launch().is_empty());
        mgr.set_enabled("default", &id, true).unwrap();
        assert!(!mgr.is_running(&installed));
        assert_eq!(mgr.take_for_launch(), [installed.install_path.clone()]);
        assert!(mgr.is_running(&installed));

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
