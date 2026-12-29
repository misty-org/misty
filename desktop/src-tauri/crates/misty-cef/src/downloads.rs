//! Download tracking, safe filename reservation, pause/resume/cancel control,
//! and agent task attribution for CEF downloads.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_DOWNLOAD_HISTORY: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadState {
    InProgress,
    Paused,
    Completed,
    Cancelled,
    Interrupted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRecord {
    pub id: String,
    pub tab_id: String,
    /// The profile it was downloaded in. One person never sees another's.
    #[serde(default)]
    pub profile_id: String,
    pub url: String,
    pub suggested_name: String,
    pub destination_path: PathBuf,
    pub mime_type: String,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent_complete: i32,
    pub state: DownloadState,
    pub started_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub task_id: Option<String>,
    pub agent_id: Option<String>,
}

#[derive(Default)]
pub struct DownloadManager {
    records: Mutex<HashMap<String, DownloadRecord>>,
    order: Mutex<Vec<String>>,
    file: Option<PathBuf>,
}

impl DownloadManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Remembers the list in `file` across restarts. Private and agents' downloads stay out of it.
    pub fn kept_at(file: PathBuf) -> Self {
        let saved: Vec<DownloadRecord> = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut records = HashMap::new();
        let mut order = Vec::new();
        for mut record in saved.into_iter().take(MAX_DOWNLOAD_HISTORY) {
            // Nothing is still running from before Misty quit.
            if matches!(
                record.state,
                DownloadState::InProgress | DownloadState::Paused
            ) {
                record.state = DownloadState::Interrupted;
            }
            order.push(record.id.clone());
            records.insert(record.id.clone(), record);
        }
        Self {
            records: Mutex::new(records),
            order: Mutex::new(order),
            file: Some(file),
        }
    }

    fn save(&self, records: &HashMap<String, DownloadRecord>, order: &[String]) {
        let Some(file) = &self.file else { return };
        let kept: Vec<&DownloadRecord> = order
            .iter()
            .filter_map(|id| records.get(id))
            .filter(|record| {
                !record.profile_id.is_empty() && !crate::profile::in_memory(&record.profile_id)
            })
            .collect();
        let Ok(bytes) = serde_json::to_vec(&kept) else {
            return;
        };
        let fresh = file.with_extension("json.new");
        if std::fs::write(&fresh, bytes).is_ok() {
            let _ = std::fs::rename(&fresh, file);
        }
    }

    /// Sanitize a suggested download filename to prevent path traversal or hidden files.
    pub fn sanitize_filename(raw: &str) -> String {
        let base = Path::new(raw)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("download");
        let cleaned: String = base
            .chars()
            .filter(|c| {
                !matches!(
                    c,
                    '/' | '\\' | '\0' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                )
            })
            .collect();
        let trimmed = cleaned.trim().trim_start_matches('.');
        if trimmed.is_empty() {
            "download".to_owned()
        } else {
            trimmed.chars().take(180).collect()
        }
    }

    /// Reserve a non-colliding destination path inside `downloads_dir`.
    pub fn reserve_path(downloads_dir: &Path, suggested_name: &str) -> PathBuf {
        let safe = Self::sanitize_filename(suggested_name);
        let initial = downloads_dir.join(&safe);
        if !initial.exists() {
            return initial;
        }
        let stem = Path::new(&safe)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("download");
        let ext = Path::new(&safe)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{e}"))
            .unwrap_or_default();
        for index in 1..=9999 {
            let candidate = downloads_dir.join(format!("{stem} ({index}){ext}"));
            if !candidate.exists() {
                return candidate;
            }
        }
        downloads_dir.join(format!("{stem}-{}{ext}", uuid::Uuid::new_v4()))
    }

    pub fn upsert(&self, record: DownloadRecord) -> DownloadRecord {
        if let (Ok(mut records), Ok(mut order)) = (self.records.lock(), self.order.lock()) {
            let before = records.insert(record.id.clone(), record.clone());
            let is_new = before.is_none();
            if is_new {
                order.push(record.id.clone());
                while order.len() > MAX_DOWNLOAD_HISTORY {
                    let oldest = order.remove(0);
                    records.remove(&oldest);
                }
            }
            if before.is_none_or(|before| before.state != record.state) {
                self.save(&records, &order);
            }
        }
        record
    }

    pub fn set_state(&self, id: &str, state: DownloadState) -> Option<DownloadRecord> {
        let mut records = self.records.lock().ok()?;
        let entry = records.get_mut(id)?;
        entry.state = state;
        entry.updated_at = Utc::now();
        Some(entry.clone())
    }

    pub fn get(&self, id: &str) -> Option<DownloadRecord> {
        self.records.lock().ok()?.get(id).cloned()
    }

    pub fn list(&self) -> Vec<DownloadRecord> {
        let (Ok(records), Ok(order)) = (self.records.lock(), self.order.lock()) else {
            return Vec::new();
        };
        order
            .iter()
            .rev()
            .filter_map(|id| records.get(id).cloned())
            .collect()
    }

    /// Forgets one ended download. The file stays where it is.
    pub fn remove(&self, id: &str) {
        self.forget(|record| record.id == id);
    }

    /// Forgets every ended download `picks` names. The files stay where they are.
    pub fn forget(&self, picks: impl Fn(&DownloadRecord) -> bool) {
        if let (Ok(mut records), Ok(mut order)) = (self.records.lock(), self.order.lock()) {
            records.retain(|_, record| {
                matches!(
                    record.state,
                    DownloadState::InProgress | DownloadState::Paused
                ) || !picks(record)
            });
            order.retain(|id| records.contains_key(id));
            self.save(&records, &order);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_malicious_download_names() {
        assert_eq!(
            DownloadManager::sanitize_filename("../../etc/passwd"),
            "passwd"
        );
        assert_eq!(DownloadManager::sanitize_filename("..hidden"), "hidden");
        assert_eq!(
            DownloadManager::sanitize_filename("report:2026?.pdf"),
            "report2026.pdf"
        );
        assert_eq!(DownloadManager::sanitize_filename(""), "download");
    }

    #[test]
    fn reserves_unique_paths_and_tracks_lifecycle() {
        let tmp = tempfile::tempdir().unwrap();
        let first = DownloadManager::reserve_path(tmp.path(), "archive.zip");
        std::fs::write(&first, b"x").unwrap();
        let second = DownloadManager::reserve_path(tmp.path(), "archive.zip");
        assert_eq!(second.file_name().unwrap(), "archive (1).zip");

        let mgr = DownloadManager::new();
        let now = Utc::now();
        mgr.upsert(DownloadRecord {
            id: "dl-1".into(),
            tab_id: "tab-1".into(),
            profile_id: "work".into(),
            url: "https://example.com/archive.zip".into(),
            suggested_name: "archive.zip".into(),
            destination_path: second,
            mime_type: "application/zip".into(),
            received_bytes: 512,
            total_bytes: Some(1024),
            percent_complete: 50,
            state: DownloadState::InProgress,
            started_at: now,
            updated_at: now,
            task_id: None,
            agent_id: None,
        });
        assert_eq!(
            mgr.set_state("dl-1", DownloadState::Paused).unwrap().state,
            DownloadState::Paused
        );
        assert_eq!(
            mgr.set_state("dl-1", DownloadState::Completed)
                .unwrap()
                .state,
            DownloadState::Completed
        );
        mgr.forget(|_| true);
        assert!(mgr.list().is_empty());
    }
}
