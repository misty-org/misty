//! Shared project access and LSP bridge inside `misty-agents`.
//!
//! Serves BOTH:
//! - SSH `PeerClass::Bridge` clients over the direct host socket (`ClientMessage::Project*`), pushing
//!   live `HostEvent::ProjectLsp` events to subscribed clients.
//! - Other computers running Misty over the signed server relay (`remote_control.rs`), using
//!   bounded LSP poll queues and 8 KiB chunk reassembly to stay safely under Misty's 12 KiB
//!   command argument limit without requiring an open desktop window.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use project::{
    LocalProjectAccess, LspEvent, LspInstallResult, LspLanguage, LspManager, LspServerStatus,
    ProjectAccess, ProjectRequest,
};
use protocol::HostEvent;

use crate::clients::Clients;

const MAX_POLL_QUEUE_PER_LSP: usize = 512;
const MAX_CHUNKS_PER_TRANSFER: usize = 256;
const MAX_CHUNK_BYTES: usize = 16 * 1024;
const CHUNK_TTL: Duration = Duration::from_secs(60);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct LspTopic {
    root: String,
    language: LspLanguage,
}

struct ChunkTransfer {
    total: usize,
    parts: Vec<Option<String>>,
    updated: Instant,
}

pub(crate) struct ProjectBridge {
    lsp: Arc<LspManager>,
    subscribers: Arc<Mutex<HashMap<LspTopic, HashSet<u64>>>>,
    poll_queues: Arc<Mutex<HashMap<LspTopic, VecDeque<LspEvent>>>>,
    chunks: Mutex<HashMap<String, ChunkTransfer>>,
}

pub(crate) fn parse_lsp_language(raw: &str) -> Result<LspLanguage, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "typescript" => Ok(LspLanguage::Typescript),
        "python" => Ok(LspLanguage::Python),
        "rust" => Ok(LspLanguage::Rust),
        "go" => Ok(LspLanguage::Go),
        other => Err(format!("Unsupported LSP language: {other}")),
    }
}

fn lsp_language_str(language: LspLanguage) -> &'static str {
    match language {
        LspLanguage::Typescript => "typescript",
        LspLanguage::Python => "python",
        LspLanguage::Rust => "rust",
        LspLanguage::Go => "go",
    }
}

/// Validates a project root requested over an SSH bridge connection.
pub(crate) fn validate_bridge_root(raw: &Path) -> Result<PathBuf, String> {
    if !raw.is_absolute()
        || raw
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("Project root must be an absolute path without '..'.".into());
    }
    let canonical = std::fs::canonicalize(raw)
        .map_err(|_| format!("Project folder does not exist: {}", raw.display()))?;
    if !canonical.is_dir() {
        return Err("Project root must be a directory.".into());
    }
    // Block Misty's own vault/keychain directory from bridge project access.
    if let Some(misty_dir) = protocol::paths::misty_root() {
        if let Ok(canon_misty) = std::fs::canonicalize(&misty_dir) {
            if canonical.starts_with(&canon_misty) {
                return Err("Misty's internal data folder cannot be opened as a project.".into());
            }
        }
    }
    Ok(canonical)
}

impl ProjectBridge {
    pub(crate) fn new(clients: Arc<Clients>) -> Arc<Self> {
        let subscribers: Arc<Mutex<HashMap<LspTopic, HashSet<u64>>>> = Arc::default();
        let poll_queues: Arc<Mutex<HashMap<LspTopic, VecDeque<LspEvent>>>> = Arc::default();

        let sub_ref = Arc::clone(&subscribers);
        let queue_ref = Arc::clone(&poll_queues);
        let lsp = LspManager::new(Arc::new(move |event: LspEvent| {
            let (root, language) = match &event {
                LspEvent::Message { root, language, .. }
                | LspEvent::Status { root, language, .. } => (root.clone(), *language),
            };
            let topic = LspTopic {
                root: root.clone(),
                language,
            };

            // 1. Push live event to subscribed SSH bridge / local app clients.
            let target_clients: Vec<u64> = {
                lock(&sub_ref)
                    .get(&topic)
                    .map(|set| set.iter().copied().collect())
                    .unwrap_or_default()
            };
            if !target_clients.is_empty() {
                if let Ok(event_json) = serde_json::to_string(&event) {
                    let host_event = HostEvent::ProjectLsp {
                        root: root.clone(),
                        language: lsp_language_str(language).to_owned(),
                        event_json,
                    };
                    for client_id in target_clients {
                        clients.send(client_id, host_event.clone());
                    }
                }
            }

            // 2. Append to bounded poll queue for signed Misty device relay callers.
            let mut queues = lock(&queue_ref);
            let queue = queues.entry(topic).or_default();
            while queue.len() >= MAX_POLL_QUEUE_PER_LSP {
                queue.pop_front();
            }
            queue.push_back(event);
        }));

        Arc::new(Self {
            lsp,
            subscribers,
            poll_queues,
            chunks: Mutex::default(),
        })
    }

    pub(crate) fn execute_project_call(
        &self,
        root: &Path,
        request_json: &str,
    ) -> Result<String, String> {
        let request: ProjectRequest = serde_json::from_str(request_json)
            .map_err(|err| format!("Invalid project request JSON: {err}"))?;
        let response = LocalProjectAccess::new(root.to_path_buf()).execute(request)?;
        serde_json::to_string(&response).map_err(|err| format!("Failed serializing response: {err}"))
    }

    pub(crate) fn lsp_status(&self, root: &Path, language: LspLanguage) -> LspServerStatus {
        self.lsp.status(root, language)
    }

    pub(crate) fn lsp_start(
        &self,
        subscriber: Option<u64>,
        root: &Path,
        language: LspLanguage,
    ) -> Result<LspServerStatus, String> {
        if let Some(client_id) = subscriber {
            let topic = LspTopic {
                root: root.to_string_lossy().into_owned(),
                language,
            };
            lock(&self.subscribers)
                .entry(topic)
                .or_default()
                .insert(client_id);
        }
        self.lsp.start(root, language)
    }

    pub(crate) fn lsp_send(
        &self,
        root: &Path,
        language: LspLanguage,
        message: String,
    ) -> Result<(), String> {
        self.lsp.send(root, language, message)
    }

    pub(crate) fn lsp_stop(&self, root: &Path, language: LspLanguage) {
        self.lsp.stop(root, language);
        let topic = LspTopic {
            root: root.to_string_lossy().into_owned(),
            language,
        };
        lock(&self.poll_queues).remove(&topic);
    }

    pub(crate) fn lsp_install(
        &self,
        root: &Path,
        language: LspLanguage,
    ) -> Result<LspInstallResult, String> {
        self.lsp.install(root, language)
    }

    pub(crate) fn lsp_poll(
        &self,
        root: &Path,
        language: LspLanguage,
        max_items: usize,
    ) -> Vec<LspEvent> {
        let topic = LspTopic {
            root: root.to_string_lossy().into_owned(),
            language,
        };
        let limit = max_items.clamp(1, 128);
        let mut queues = lock(&self.poll_queues);
        let Some(queue) = queues.get_mut(&topic) else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(limit.min(queue.len()));
        for _ in 0..limit {
            let Some(item) = queue.pop_front() else {
                break;
            };
            out.push(item);
        }
        out
    }

    /// Reassembles chunked payloads (>8 KiB) sent across Misty's 12 KiB command relay.
    /// Returns `Ok(Some(full_payload))` once all chunks have arrived, `Ok(None)` while waiting.
    pub(crate) fn push_chunk(
        &self,
        transfer_id: &str,
        index: usize,
        total: usize,
        chunk: String,
    ) -> Result<Option<String>, String> {
        if transfer_id.is_empty() || transfer_id.len() > 128 {
            return Err("Invalid chunk transfer_id.".into());
        }
        if total == 0 || total > MAX_CHUNKS_PER_TRANSFER || index >= total {
            return Err("Invalid chunk index or total.".into());
        }
        if chunk.len() > MAX_CHUNK_BYTES {
            return Err("Chunk exceeds safety limit.".into());
        }
        let now = Instant::now();
        let mut guard = lock(&self.chunks);
        guard.retain(|_, item| now.saturating_duration_since(item.updated) < CHUNK_TTL);

        let entry = guard
            .entry(transfer_id.to_owned())
            .or_insert_with(|| ChunkTransfer {
                total,
                parts: vec![None; total],
                updated: now,
            });
        if entry.total != total {
            return Err("Chunk total mismatch.".into());
        }
        entry.parts[index] = Some(chunk);
        entry.updated = now;

        if entry.parts.iter().all(Option::is_some) {
            let complete = guard.remove(transfer_id).expect("transfer present");
            let mut combined = String::new();
            for part in complete.parts {
                if let Some(piece) = part {
                    combined.push_str(&piece);
                }
            }
            return Ok(Some(combined));
        }
        Ok(None)
    }

    pub(crate) fn unsubscribe_client(&self, client_id: u64) {
        let mut subs = lock(&self.subscribers);
        subs.retain(|_, set| {
            set.remove(&client_id);
            !set.is_empty()
        });
    }

    pub(crate) fn stop_all(&self) {
        self.lsp.stop_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reassembles_out_of_order_chunks_for_12kib_relay() {
        let bridge = ProjectBridge::new(Arc::new(Clients::default()));
        assert_eq!(bridge.push_chunk("tx-1", 1, 2, "world".into()).unwrap(), None);
        assert_eq!(
            bridge.push_chunk("tx-1", 0, 2, "hello ".into()).unwrap(),
            Some("hello world".into())
        );
    }

    #[test]
    fn rejects_relative_and_parent_traversal_roots() {
        assert!(validate_bridge_root(Path::new("relative/path")).is_err());
        assert!(validate_bridge_root(Path::new("/tmp/../etc")).is_err());
    }
}
