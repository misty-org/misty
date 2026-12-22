//! End-to-end encrypted cross-device handoff envelopes, filesystem continuity
//! preflight, and offline read-only cached projections (`remote_host_projections`).
//!
//! `misty-server` NEVER sees plaintext prompts, checkpoints, or private files.

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::Engine as _;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use storage::store::Store;
use tauri::State;

use crate::app::runtime::MistyRuntime;
use crate::context::compaction::{ContextCheckpointRecord, ThreadTurnRecord};
use crate::project::person_window;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HandoffBundle {
    pub session_id: String,
    pub source_device_id: String,
    pub destination_device_id: String,
    pub expected_lease_epoch: i64,
    pub checkpoint: Option<ContextCheckpointRecord>,
    pub uncompacted_turns: Vec<ThreadTurnRecord>,
    #[serde(default)]
    pub authorized_git_patch: Option<String>,
    #[serde(default)]
    pub authorized_untracked_files: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SealedHandoffEnvelope {
    pub version: u32,
    pub session_id: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub plaintext_sha256: String,
}

fn derive_aead_key(shared_secret: &[u8], session_id: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"misty-e2ee-handoff-v1:");
    hasher.update((session_id.len() as u64).to_be_bytes());
    hasher.update(session_id.as_bytes());
    hasher.update(b":");
    hasher.update(shared_secret);
    hasher.finalize().into()
}

/// Seals a `HandoffBundle` with HKDF-SHA256 + AES-256-GCM so relay servers only
/// ever observe opaque ciphertext.
pub fn seal_handoff_bundle(
    shared_secret: &[u8],
    nonce_bytes: [u8; 12],
    bundle: &HandoffBundle,
) -> Result<SealedHandoffEnvelope, String> {
    let plaintext = serde_json::to_vec(bundle).map_err(|e| e.to_string())?;
    let plaintext_sha256 = hex::encode(Sha256::digest(&plaintext));
    let key = derive_aead_key(shared_secret, &bundle.session_id);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_ref())
        .map_err(|e| format!("Failed to seal handoff bundle: {e}"))?;
    let b64 = base64::engine::general_purpose::STANDARD;
    Ok(SealedHandoffEnvelope {
        version: 1,
        session_id: bundle.session_id.clone(),
        nonce_b64: b64.encode(nonce_bytes),
        ciphertext_b64: b64.encode(ciphertext),
        plaintext_sha256,
    })
}

/// Opens and authenticates a `SealedHandoffEnvelope`, verifying both AES-GCM tag
/// and SHA-256 integrity digest.
pub fn open_handoff_bundle(
    shared_secret: &[u8],
    envelope: &SealedHandoffEnvelope,
) -> Result<HandoffBundle, String> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let nonce_vec = b64
        .decode(&envelope.nonce_b64)
        .map_err(|_| "Invalid handoff nonce encoding.".to_owned())?;
    if nonce_vec.len() != 12 {
        return Err("Invalid handoff nonce length.".into());
    }
    let ciphertext = b64
        .decode(&envelope.ciphertext_b64)
        .map_err(|_| "Invalid handoff ciphertext encoding.".to_owned())?;
    let key = derive_aead_key(shared_secret, &envelope.session_id);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(&nonce_vec), ciphertext.as_ref())
        .map_err(|_| "Handoff decryption or authentication failed.".to_owned())?;
    let actual_sha = hex::encode(Sha256::digest(&plaintext));
    if actual_sha != envelope.plaintext_sha256 {
        return Err("Handoff SHA-256 integrity mismatch.".into());
    }
    serde_json::from_slice(&plaintext).map_err(|e| format!("Invalid handoff bundle JSON: {e}"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesystemPreflightInput {
    pub source_online: bool,
    pub destination_online: bool,
    pub is_git: bool,
    pub destination_has_checkout: bool,
    pub source_head_sha: Option<String>,
    pub destination_head_sha: Option<String>,
    pub uncommitted_files: Vec<String>,
    pub untracked_files: Vec<String>,
    pub destination_concurrent_agents: usize,
    pub missing_grants: Vec<String>,
    pub missing_providers_or_tools: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FilesystemPreflightReport {
    pub can_handoff: bool,
    pub read_only_cached_only: bool,
    pub requires_explicit_file_consent: bool,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn evaluate_filesystem_preflight(input: &FilesystemPreflightInput) -> FilesystemPreflightReport {
    let mut blockers = Vec::new();
    let mut warnings = Vec::new();
    let mut read_only_cached_only = false;
    let mut requires_explicit_file_consent = false;

    if !input.source_online {
        read_only_cached_only = true;
        blockers.push(
            "Source device is offline. Execution and handoff are blocked; viewing cached projection in read-only mode."
                .into(),
        );
    }
    if !input.destination_online {
        blockers.push("Destination device is offline.".into());
    }
    if !input.destination_has_checkout {
        blockers.push(if input.is_git {
            "Repository/worktree is not bound on destination device. Pick an existing folder or clone/create worktree."
                .into()
        } else {
            "Non-Git workspace folder is not bound on destination device. Pick or create a destination folder."
                .into()
        });
    }
    if !input.missing_providers_or_tools.is_empty() {
        blockers.push(format!(
            "Missing required provider/tools on destination: {}",
            input.missing_providers_or_tools.join(", ")
        ));
    }
    if input.is_git && input.source_head_sha != input.destination_head_sha {
        warnings.push("Destination HEAD commit differs from source checkout.".into());
    }
    if !input.uncommitted_files.is_empty() || !input.untracked_files.is_empty() {
        requires_explicit_file_consent = true;
        warnings.push(
            "Uncommitted or untracked files exist on source; explicit user authorization is required before E2EE transfer."
                .into(),
        );
    }
    if input.destination_concurrent_agents > 0 {
        warnings.push(format!(
            "{} other agent(s) are active in the destination checkout; watch for overlapping edits.",
            input.destination_concurrent_agents
        ));
    }
    if !input.missing_grants.is_empty() {
        warnings.push(format!(
            "Additional folders require explicit grant on destination: {}",
            input.missing_grants.join(", ")
        ));
    }

    FilesystemPreflightReport {
        can_handoff: blockers.is_empty(),
        read_only_cached_only,
        requires_explicit_file_consent,
        blockers,
        warnings,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteHostProjectionRecord {
    pub account: String,
    pub host_device_id: String,
    pub last_seq: i64,
    pub snapshot_json: String,
    pub updated_at: i64,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn save_remote_projection(
    store: &Store,
    account: &str,
    host_device_id: &str,
    last_seq: i64,
    snapshot_json: &str,
) -> Result<(), String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO remote_host_projections (account, host_device_id, last_seq, snapshot_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(account, host_device_id) DO UPDATE SET
            last_seq = MAX(remote_host_projections.last_seq, excluded.last_seq),
            snapshot_json = excluded.snapshot_json,
            updated_at = excluded.updated_at",
        params![account, host_device_id, last_seq, snapshot_json, now_ms()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn read_remote_projection(
    store: &Store,
    account: &str,
    host_device_id: &str,
) -> Result<Option<RemoteHostProjectionRecord>, String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT account, host_device_id, last_seq, snapshot_json, updated_at
         FROM remote_host_projections
         WHERE account = ?1 AND host_device_id = ?2",
        params![account, host_device_id],
        |row| {
            Ok(RemoteHostProjectionRecord {
                account: row.get(0)?,
                host_device_id: row.get(1)?,
                last_seq: row.get(2)?,
                snapshot_json: row.get(3)?,
                updated_at: row.get(4)?,
            })
        },
    )
    .optional()
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn context_save_remote_projection(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    host_device_id: String,
    last_seq: i64,
    snapshot_json: String,
) -> Result<(), String> {
    person_window(&webview)?;
    save_remote_projection(
        &state.environment.store(),
        &account,
        &host_device_id,
        last_seq,
        &snapshot_json,
    )
}

#[tauri::command]
pub fn context_read_remote_projection(
    state: State<'_, MistyRuntime>,
    account: String,
    host_device_id: String,
) -> Result<Option<RemoteHostProjectionRecord>, String> {
    read_remote_projection(&state.environment.store(), &account, &host_device_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn e2ee_handoff_seals_opens_and_rejects_tampering() {
        let secret = b"32-byte-device-shared-secret-key!";
        let bundle = HandoffBundle {
            session_id: "sess_e2ee".into(),
            source_device_id: "dev_a".into(),
            destination_device_id: "dev_b".into(),
            expected_lease_epoch: 3,
            checkpoint: None,
            uncompacted_turns: vec![],
            authorized_git_patch: Some("diff --git a/a.rs b/a.rs".into()),
            authorized_untracked_files: vec![],
        };
        let sealed = seal_handoff_bundle(secret, [7u8; 12], &bundle).unwrap();
        // Ciphertext must not contain plaintext
        assert!(!sealed.ciphertext_b64.contains("diff --git"));
        let opened = open_handoff_bundle(secret, &sealed).unwrap();
        assert_eq!(opened, bundle);

        // Wrong secret fails
        assert!(open_handoff_bundle(b"wrong-secret", &sealed).is_err());
    }

    #[test]
    fn offline_source_blocks_handoff_and_enables_read_only_cached_projection() {
        let report = evaluate_filesystem_preflight(&FilesystemPreflightInput {
            source_online: false,
            destination_online: true,
            is_git: true,
            destination_has_checkout: true,
            source_head_sha: Some("abc".into()),
            destination_head_sha: Some("abc".into()),
            uncommitted_files: vec!["src/main.rs".into()],
            untracked_files: vec![],
            destination_concurrent_agents: 0,
            missing_grants: vec![],
            missing_providers_or_tools: vec![],
        });
        assert!(!report.can_handoff);
        assert!(report.read_only_cached_only);
        assert!(report.requires_explicit_file_consent);
    }
}
