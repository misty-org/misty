//! Persisted per-computer update policy and last-checked status shared by `misty-agents` and the desktop app.

use std::path::PathBuf;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::protocol::paths;

const DEFAULT_STABLE_MANIFEST: &str =
    "https://github.com/misty-org/misty/releases/latest/download/latest.json";
const DEFAULT_RC_MANIFEST: &str =
    "https://github.com/misty-org/misty/releases/latest/download/rc.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostUpdatePolicy {
    #[serde(default = "default_true")]
    pub auto_update: bool,
    #[serde(default = "default_channel")]
    pub channel: String,
    #[serde(default)]
    pub pinned_version: String,
    #[serde(default)]
    pub deferred_until: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_requested_at: Option<String>,
}

fn default_true() -> bool {
    true
}

fn default_channel() -> String {
    "stable".to_owned()
}

impl Default for HostUpdatePolicy {
    fn default() -> Self {
        Self {
            auto_update: true,
            channel: default_channel(),
            pinned_version: String::new(),
            deferred_until: String::new(),
            force_requested_at: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HostUpdateStatus {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_checked_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_version: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn policy_path() -> PathBuf {
    paths::misty_root()
        .unwrap_or_else(|| PathBuf::from(".misty"))
        .join("host_update_policy.json")
}

pub fn status_path() -> PathBuf {
    paths::misty_root()
        .unwrap_or_else(|| PathBuf::from(".misty"))
        .join("host_update_status.json")
}

impl HostUpdatePolicy {
    pub fn normalized(mut self) -> Self {
        let ch = self.channel.trim().to_ascii_lowercase();
        self.channel = if ch == "rc" {
            "rc".to_owned()
        } else {
            "stable".to_owned()
        };
        self.pinned_version = self.pinned_version.trim().to_owned();
        self.deferred_until = self.deferred_until.trim().to_owned();
        self
    }

    pub fn load() -> Self {
        std::fs::read_to_string(policy_path())
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .map(Self::normalized)
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = policy_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        let body = serde_json::to_string_pretty(&self.clone().normalized())
            .map_err(|err| err.to_string())?;
        std::fs::write(&path, body).map_err(|err| err.to_string())
    }

    pub fn is_deferred_at(&self, now: DateTime<Utc>) -> bool {
        let raw = self.deferred_until.trim();
        if raw.is_empty() {
            return false;
        }
        if let Ok(ts) = DateTime::parse_from_rfc3339(raw) {
            return ts.with_timezone(&Utc) > now;
        }
        if let Ok(date) = NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
            if let Some(end_of_day) = date.and_hms_opt(23, 59, 59) {
                return end_of_day.and_utc() > now;
            }
        }
        false
    }

    /// Returns a skip reason if an automatic update check should not run right now.
    pub fn should_skip_check(
        &self,
        now: DateTime<Utc>,
        current_version: &str,
        force: bool,
    ) -> Option<&'static str> {
        if !force {
            if !self.auto_update {
                return Some("disabled");
            }
            if self.is_deferred_at(now) {
                return Some("deferred");
            }
        }
        let pin = self.pinned_version.trim().trim_start_matches('v');
        let cur = current_version.trim().trim_start_matches('v');
        if !pin.is_empty() && pin == cur {
            return Some("pinned_current");
        }
        None
    }

    pub fn allows_target_version(&self, candidate: &str) -> bool {
        let pin = self.pinned_version.trim().trim_start_matches('v');
        if pin.is_empty() {
            return true;
        }
        candidate.trim().trim_start_matches('v') == pin
    }

    pub fn manifest_url(&self) -> String {
        if let Ok(override_url) = std::env::var("MISTY_UPDATE_MANIFEST_URL") {
            let trimmed = override_url.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
        if self.channel == "rc" {
            DEFAULT_RC_MANIFEST.to_owned()
        } else {
            DEFAULT_STABLE_MANIFEST.to_owned()
        }
    }
}

impl HostUpdateStatus {
    pub fn load() -> Self {
        std::fs::read_to_string(status_path())
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = status_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(body) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(&path, body);
        }
    }
}
