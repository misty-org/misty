//! Per-profile `CefRequestContext` management and isolation.
//!
//! Each named profile maps to an isolated disk cache & cookie store under
//! `<data folder>/profiles/<profile_id>/`. Incognito profiles use an
//! in-memory `CefRequestContext` with no disk persistence.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserProfileInfo {
    pub id: String,
    pub name: String,
    pub incognito: bool,
    pub cache_path: Option<PathBuf>,
}

/// The one profile every agent's page shares. It lives in memory, so the person's extensions,
/// which Chromium loads into every profile on disk, never run in it.
pub const AGENTS: &str = "private-agents";

/// Names the profile of one chat's pages, which goes with the last of them.
pub const AGENT_CHAT_PREFIX: &str = "private-agents-chat-";

/// Per-Bot authenticated in-memory profile prefix (`private-bot-<bot_id>`).
pub const BOT_PREFIX: &str = "private-bot-";

/// Ephemeral signed-out open-web Bot profile prefix (`private-openweb-<run_id>`).
pub const OPEN_WEB_PREFIX: &str = "private-openweb-";

/// Names the profile a window's private tabs share, before its own id.
pub const PRIVATE_TABS: &str = "private-tabs-";

pub fn in_memory(id: &str) -> bool {
    id.starts_with("private-")
}

/// Returns true if `id` identifies any Bot or agent profile where extensions are strictly forbidden.
pub fn is_bot_or_agent(id: &str) -> bool {
    let trimmed = id.trim();
    trimmed == AGENTS
        || trimmed.starts_with(&format!("{AGENTS}-"))
        || trimmed.starts_with(BOT_PREFIX)
        || trimmed.starts_with(OPEN_WEB_PREFIX)
        || in_memory(trimmed)
}

pub struct ProfileRegistry {
    root: PathBuf,
    profiles: Mutex<HashMap<String, BrowserProfileInfo>>,
}

impl ProfileRegistry {
    pub fn new(root: PathBuf) -> Self {
        let mut initial = HashMap::new();
        let default_path = root.join("default");
        initial.insert(
            "default".to_owned(),
            BrowserProfileInfo {
                id: "default".to_owned(),
                name: "Personal".to_owned(),
                incognito: false,
                cache_path: Some(default_path),
            },
        );
        Self {
            root,
            profiles: Mutex::new(initial),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Validate a profile ID to prevent path traversal (`..`, slashes, etc.).
    pub fn validate_id(id: &str) -> Result<String, String> {
        let trimmed = id.trim();
        let valid = !trimmed.is_empty()
            && trimmed.len() <= 64
            && trimmed
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !valid {
            return Err(
                "Profile ID must be 1–64 ASCII alphanumeric, `-`, or `_` characters.".to_owned(),
            );
        }
        Ok(trimmed.to_owned())
    }

    pub fn ensure_profile(
        &self,
        id: &str,
        name: Option<&str>,
        incognito: bool,
    ) -> Result<BrowserProfileInfo, String> {
        let id = Self::validate_id(id)?;
        let mut map = self
            .profiles
            .lock()
            .map_err(|_| "Profile registry lock poisoned".to_owned())?;
        if let Some(existing) = map.get(&id) {
            return Ok(existing.clone());
        }
        let incognito = incognito || in_memory(&id);
        let cache_path = if incognito {
            None
        } else {
            let dir = self.root.join(&id);
            std::fs::create_dir_all(&dir).map_err(|e| {
                format!(
                    "failed to create profile directory `{}`: {e}",
                    dir.display()
                )
            })?;
            Some(dir)
        };
        let info = BrowserProfileInfo {
            id: id.clone(),
            name: name.unwrap_or(&id).to_owned(),
            incognito,
            cache_path,
        };
        map.insert(id, info.clone());
        Ok(info)
    }

    /// Ensures an isolated in-memory Bot profile (`MySites` or `OpenWeb`) with
    /// extensions strictly disabled and no Chromium disk cache.
    pub fn ensure_bot_profile(
        &self,
        kind: &crate::bot_profile::BotBrowserProfileKind,
    ) -> Result<BrowserProfileInfo, String> {
        let id = kind.profile_id()?;
        let label = match kind {
            crate::bot_profile::BotBrowserProfileKind::MySites { bot_id } => {
                format!("Bot ({bot_id})")
            }
            crate::bot_profile::BotBrowserProfileKind::OpenWeb { run_id } => {
                format!("Open Web ({run_id})")
            }
        };
        self.ensure_profile(&id, Some(&label), true)
    }

    pub fn list(&self) -> Vec<BrowserProfileInfo> {
        self.profiles
            .lock()
            .map(|map| map.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<BrowserProfileInfo> {
        self.profiles
            .lock()
            .ok()
            .and_then(|map| map.get(id).cloned())
    }

    /// Clear cached website data (cookies, storage, cache) for a persistent profile.
    pub fn clear_profile_data(&self, id: &str) -> Result<(), String> {
        let id = Self::validate_id(id)?;
        let dir = self.root.join(&id);
        if dir.exists() {
            // Preserve installed extensions while wiping site storage/cookies/cache.
            for entry in
                std::fs::read_dir(&dir).map_err(|e| format!("failed to read profile dir: {e}"))?
            {
                let entry = entry.map_err(|e| format!("failed to inspect entry: {e}"))?;
                let file_name = entry.file_name();
                if file_name == "misty-extensions"
                    || file_name == "extensions"
                    || file_name == "extensions.json"
                {
                    continue;
                }
                let path = entry.path();
                if path.is_dir() {
                    let _ = std::fs::remove_dir_all(&path);
                } else {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
        Ok(())
    }

    /// Build a `cef::RequestContextSettings` for a profile.
    pub fn cef_request_context_settings(
        &self,
        profile: &BrowserProfileInfo,
    ) -> cef::RequestContextSettings {
        if profile.incognito {
            cef::RequestContextSettings {
                persist_session_cookies: 0,
                ..Default::default()
            }
        } else {
            let cache_str = profile
                .cache_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            cef::RequestContextSettings {
                cache_path: cef::CefString::from(cache_str.as_str()),
                persist_session_cookies: 1,
                ..Default::default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_path_traversal_profile_ids() {
        assert!(ProfileRegistry::validate_id("../escape").is_err());
        assert!(ProfileRegistry::validate_id("a/b").is_err());
        assert!(ProfileRegistry::validate_id("").is_err());
        assert_eq!(ProfileRegistry::validate_id("work_1").unwrap(), "work_1");
    }

    #[test]
    fn clear_profile_data_preserves_extensions() {
        let tmp = tempfile::tempdir().unwrap();
        let registry = ProfileRegistry::new(tmp.path().to_path_buf());
        let profile = registry
            .ensure_profile("work", Some("Work"), false)
            .unwrap();
        let dir = profile.cache_path.unwrap();
        std::fs::create_dir_all(dir.join("misty-extensions/abc")).unwrap();
        std::fs::create_dir_all(dir.join("extensions/abc")).unwrap();
        std::fs::write(dir.join("extensions.json"), "[]").unwrap();
        std::fs::write(dir.join("Cookies"), "secret-cookie").unwrap();

        registry.clear_profile_data("work").unwrap();
        assert!(!dir.join("Cookies").exists());
        assert!(dir.join("misty-extensions/abc").exists());
        assert!(dir.join("extensions/abc").exists());
        assert!(dir.join("extensions.json").exists());
    }
}
