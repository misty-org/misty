//! Desktop Tauri commands for Agent Control device keys, biometric step-up signing,
//! local device revocation blocklist, and global Bot stop (Milestone 2).
//!
//! Each device maintains TWO named ES256 (`P-256`) keys sealed in `misty_core::storage::keychain`:
//! - `user_present`: used only after Touch ID / macOS login password verification
//!   (raising Bot powers, device confirmation/revocation, script approval).
//! - `background`: used for non-elevating operations (lowering powers, turn taint marks).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use misty_core::auth::{
    ProofKey, DOMAIN_APPROVAL_ANSWER, DOMAIN_AUTOMATION_SCRIPT, DOMAIN_BOT_CARD,
    DOMAIN_DEVICE_CONFIRM, DOMAIN_DEVICE_REVOKE, DOMAIN_PERMISSIONS, DOMAIN_TURN_TAINT,
};
use misty_core::storage::store::Store;
use tauri::{AppHandle, State, Webview};
use zeroize::Zeroizing;

use crate::app::runtime::MistyRuntime;
use crate::devices::biometrics::{self, BiometricAvailability};
use crate::project::person_window;

const KEY_SERVICE: &str = "com.mistysys.desktop.agent-control";
const MAX_PAYLOAD_BYTES: usize = 65_536;

const ALLOWED_DOMAINS: &[&str] = &[
    DOMAIN_DEVICE_CONFIRM,
    DOMAIN_DEVICE_REVOKE,
    DOMAIN_BOT_CARD,
    DOMAIN_AUTOMATION_SCRIPT,
    DOMAIN_TURN_TAINT,
    DOMAIN_APPROVAL_ANSWER,
    DOMAIN_PERMISSIONS,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeviceKeyKind {
    UserPresent,
    Background,
}

impl DeviceKeyKind {
    fn slot_suffix(self) -> &'static str {
        match self {
            Self::UserPresent => "user_present",
            Self::Background => "background",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceKeysSummary {
    pub device_id: String,
    pub user_present_jkt: String,
    pub user_present_jwk: Value,
    pub background_jkt: String,
    pub background_jwk: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SignedRecordOutput {
    pub signature: String,
    pub signer_device_id: String,
    pub signer_jkt: String,
    pub issued_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StopAllBotsResult {
    pub stopped_runs: usize,
}

static KEY_CACHE: LazyLock<Mutex<HashMap<String, Zeroizing<Vec<u8>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn validate_identifier(raw: &str, label: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(format!("Invalid {label}."));
    }
    Ok(trimmed.to_owned())
}

fn validate_domain(domain: &str) -> Result<&'static str, String> {
    let trimmed = domain.trim();
    ALLOWED_DOMAINS
        .iter()
        .copied()
        .find(|allowed| *allowed == trimmed)
        .ok_or_else(|| format!("Unsupported signing domain `{trimmed}`."))
}

fn load_or_create_key(
    account_id: &str,
    device_id: &str,
    kind: DeviceKeyKind,
) -> Result<ProofKey, String> {
    let slot = format!(
        "agent-control/{account_id}:{device_id}:{}",
        kind.slot_suffix()
    );
    if let Some(secret) = KEY_CACHE
        .lock()
        .ok()
        .and_then(|cache| cache.get(&slot).map(|b| Zeroizing::new((**b).clone())))
    {
        return ProofKey::from_secret(&secret).map_err(|e| e.to_string());
    }

    let key = match misty_core::storage::keychain::load(KEY_SERVICE, &slot)
        .map_err(|e| format!("Could not read device signing key: {e}"))?
    {
        Some(encoded) => {
            let bytes = STANDARD_NO_PAD
                .decode(encoded.trim())
                .map_err(|_| "Stored device signing key is damaged.".to_owned())?;
            ProofKey::from_secret(&bytes).map_err(|e| e.to_string())?
        }
        None => {
            let generated = ProofKey::generate().map_err(|e| e.to_string())?;
            let secret = generated.secret();
            let encoded = STANDARD_NO_PAD.encode(secret.as_slice());
            misty_core::storage::keychain::store(KEY_SERVICE, &slot, &encoded)
                .map_err(|e| format!("Could not seal device signing key: {e}"))?;
            generated
        }
    };

    if let Ok(mut cache) = KEY_CACHE.lock() {
        cache.insert(slot, key.secret());
    }
    Ok(key)
}

pub(crate) fn device_keys_summary(
    account_id: &str,
    device_id: &str,
) -> Result<DeviceKeysSummary, String> {
    let account = validate_identifier(account_id, "account_id")?;
    let device = validate_identifier(device_id, "device_id")?;
    let user_present = load_or_create_key(&account, &device, DeviceKeyKind::UserPresent)?;
    let background = load_or_create_key(&account, &device, DeviceKeyKind::Background)?;
    Ok(DeviceKeysSummary {
        device_id: device,
        user_present_jkt: user_present.thumbprint().to_owned(),
        user_present_jwk: user_present.jwk().clone(),
        background_jkt: background.thumbprint().to_owned(),
        background_jwk: background.jwk().clone(),
    })
}

/// This computer's keys, and the background one itself, which Misty's own program in the background signs with.
pub(crate) fn keys_for_host(
    account_id: &str,
    device_id: &str,
) -> Result<(DeviceKeysSummary, String), String> {
    let keys = device_keys_summary(account_id, device_id)?;
    let background = load_or_create_key(
        &validate_identifier(account_id, "account_id")?,
        &keys.device_id,
        DeviceKeyKind::Background,
    )?;
    Ok((keys, STANDARD_NO_PAD.encode(background.secret().as_slice())))
}

fn key_kind_for_domain(domain: &str, require_biometric: bool) -> DeviceKeyKind {
    match domain {
        DOMAIN_DEVICE_CONFIRM
        | DOMAIN_DEVICE_REVOKE
        | DOMAIN_AUTOMATION_SCRIPT
        | DOMAIN_APPROVAL_ANSWER
        | DOMAIN_PERMISSIONS => DeviceKeyKind::UserPresent,
        DOMAIN_BOT_CARD => {
            if require_biometric {
                DeviceKeyKind::UserPresent
            } else {
                DeviceKeyKind::Background
            }
        }
        _ => {
            if require_biometric {
                DeviceKeyKind::UserPresent
            } else {
                DeviceKeyKind::Background
            }
        }
    }
}

/// Recursively canonicalizes a `serde_json::Value` by sorting every JSON object's
/// keys lexicographically with compact formatting, matching Go's `json.Marshal`
/// and JS `canonicalJsonStringify` byte-for-byte regardless of `serde_json` features.
pub(crate) fn canonical_json_bytes(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    write_canonical_json(value, &mut out);
    out
}

fn write_canonical_json(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            let _ = serde_json::to_writer(&mut *out, value);
        }
        Value::Array(items) => {
            out.push(b'[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(b',');
                }
                write_canonical_json(item, out);
            }
            out.push(b']');
        }
        Value::Object(map) => {
            let mut entries: Vec<(&str, &Value)> =
                map.iter().map(|(k, v)| (k.as_str(), v)).collect();
            entries.sort_unstable_by_key(|(a, _)| *a);
            out.push(b'{');
            for (idx, (key, val)) in entries.into_iter().enumerate() {
                if idx > 0 {
                    out.push(b',');
                }
                let _ = serde_json::to_writer(&mut *out, key);
                out.push(b':');
                write_canonical_json(val, out);
            }
            out.push(b'}');
        }
    }
}

pub(crate) async fn sign_record_for_device(
    account_id: &str,
    device_id: &str,
    domain: &str,
    payload_json: &str,
    version: i64,
    reason: &str,
    require_biometric: bool,
) -> Result<SignedRecordOutput, String> {
    let account = validate_identifier(account_id, "account_id")?;
    let device = validate_identifier(device_id, "device_id")?;
    let checked_domain = validate_domain(domain)?;
    if payload_json.is_empty() || payload_json.len() > MAX_PAYLOAD_BYTES {
        return Err("Signed record payload is empty or exceeds size limit.".to_owned());
    }
    let parsed = serde_json::from_str::<Value>(payload_json)
        .map_err(|_| "Signed record payload must be valid JSON.".to_owned())?;

    if require_biometric {
        biometrics::authenticate(reason).await?;
    }

    let kind = key_kind_for_domain(checked_domain, require_biometric);
    let payload_bytes = canonical_json_bytes(&parsed);
    let issued_at = now_secs();

    tokio::task::spawn_blocking(move || {
        let key = load_or_create_key(&account, &device, kind)?;
        let signature = key
            .sign_record(checked_domain, &payload_bytes, version, issued_at)
            .map_err(|e| e.to_string())?;
        Ok(SignedRecordOutput {
            signature,
            signer_device_id: device,
            signer_jkt: key.thumbprint().to_owned(),
            issued_at,
        })
    })
    .await
    .map_err(|e| format!("Signing task failed: {e}"))?
}

/// Signs a Bot's card for the background program, with the key that can't add to a Bot's power. Nobody has
/// to be at the computer.
pub(crate) async fn sign_card_in_background(
    account_id: &str,
    payload_json: &str,
    version: i64,
) -> Result<misty_core::protocol::agent_runs::SignedCard, String> {
    check_card_record(payload_json, version)?;
    let device_id = account_device_id()?;
    let signed = sign_record_for_device(
        account_id,
        &device_id,
        DOMAIN_BOT_CARD,
        payload_json,
        version,
        "",
        false,
    )
    .await?;
    Ok(misty_core::protocol::agent_runs::SignedCard {
        signature: signed.signature,
        device_id: signed.signer_device_id,
    })
}

/// A card's record names its Bot and the version it is signed for.
fn check_card_record(payload_json: &str, version: i64) -> Result<(), String> {
    let record: Value = serde_json::from_str(payload_json)
        .map_err(|_| "The Bot's card can't be read.".to_owned())?;
    let named = record["bot_id"].as_str().is_some_and(|id| !id.is_empty());
    if version < 1
        || !named
        || !record["card"].is_object()
        || record["card_version"].as_i64() != Some(version)
    {
        return Err("The Bot's card can't be read.".to_owned());
    }
    Ok(())
}

pub(crate) fn record_revoked_device(
    store: &Store,
    account_id: &str,
    device_id: &str,
) -> Result<(), String> {
    let account = validate_identifier(account_id, "account_id")?;
    let device = validate_identifier(device_id, "device_id")?;
    let now = now_secs() as i64;
    let conn = store.connect().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO local_removed_devices (account, device_id, revoked_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT (account, device_id) DO UPDATE SET revoked_at = excluded.revoked_at",
        params![account, device, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[allow(dead_code)]
pub(crate) fn is_device_revoked_local(store: &Store, account_id: &str, device_id: &str) -> bool {
    let Ok(conn) = store.connect() else {
        return false;
    };
    conn.query_row(
        "SELECT 1 FROM local_removed_devices WHERE account = ?1 AND device_id = ?2",
        params![account_id, device_id],
        |_| Ok(true),
    )
    .unwrap_or(false)
}

#[tauri::command]
pub async fn agent_control_biometric_status(
    webview: Webview,
) -> Result<BiometricAvailability, String> {
    person_window(&webview)?;
    tokio::task::spawn_blocking(biometrics::status)
        .await
        .map_err(|e| format!("Could not check biometric availability: {e}"))
}

/// The id this computer signs in with. The server and Misty's host look its keys up by that one, not by
/// the id of this app's own chats.
pub(crate) fn account_device_id() -> Result<String, String> {
    crate::server_api::device()
        .map(|(id, _)| id)
        .ok_or_else(|| "This device isn't ready.".to_owned())
}

#[tauri::command]
pub async fn agent_control_device_keys(
    webview: Webview,
    account_id: String,
) -> Result<DeviceKeysSummary, String> {
    person_window(&webview)?;
    let device_id = account_device_id()?;
    tokio::task::spawn_blocking(move || device_keys_summary(&account_id, &device_id))
        .await
        .map_err(|e| format!("Could not load device keys: {e}"))?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn agent_control_sign_record(
    webview: Webview,
    account_id: String,
    domain: String,
    payload_json: String,
    version: i64,
    reason: String,
    require_biometric: bool,
) -> Result<SignedRecordOutput, String> {
    person_window(&webview)?;
    let device_id = account_device_id()?;
    sign_record_for_device(
        &account_id,
        &device_id,
        &domain,
        &payload_json,
        version,
        &reason,
        require_biometric,
    )
    .await
}

#[tauri::command]
pub async fn agent_control_revoke_device_local(
    webview: Webview,
    runtime: State<'_, MistyRuntime>,
    account_id: String,
    device_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let store = runtime.environment.store();
    tokio::task::spawn_blocking(move || record_revoked_device(&store, &account_id, &device_id))
        .await
        .map_err(|e| format!("Could not record revoked device: {e}"))?
}

#[tauri::command]
pub async fn agent_control_stop_all_bots(
    webview: Webview,
    app: AppHandle,
    account_id: String,
) -> Result<StopAllBotsResult, String> {
    person_window(&webview)?;
    let account = validate_identifier(&account_id, "account_id")?;

    crate::browser::bot_browser::pause_all_for_account(&app, &account);
    // Bots run in the background program, which holds each of them until its owner confirms it again.
    let Ok(hub) = crate::host::current() else {
        return Ok(StopAllBotsResult { stopped_runs: 0 });
    };
    let stop = hub.request(misty_core::protocol::ClientMessage::StopAllBots);
    match tokio::time::timeout(Duration::from_secs(20), stop).await {
        Ok(Ok(misty_core::protocol::Reply::Count(stopped_runs))) => Ok(StopAllBotsResult { stopped_runs }),
        Ok(Err(error)) => Err(format!(
            "The Bots on this computer couldn't be stopped. {error}"
        )),
        _ => Err("The Bots on this computer couldn't be stopped. Try again.".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use misty_core::auth::verify_signed_record;

    #[test]
    fn generates_two_distinct_p256_keys_and_persists_them() {
        let acct = format!("acct_{}", uuid::Uuid::new_v4().simple());
        let dev = "device_0123456789abcdef";
        let first = device_keys_summary(&acct, dev).unwrap();
        assert_eq!(first.device_id, dev);
        assert_ne!(first.user_present_jkt, first.background_jkt);
        assert_eq!(first.user_present_jwk["crv"], "P-256");
        assert_eq!(first.background_jwk["crv"], "P-256");
        assert!(first.user_present_jwk.get("d").is_none());
        assert!(first.background_jwk.get("d").is_none());

        let second = device_keys_summary(&acct, dev).unwrap();
        assert_eq!(first, second);
    }

    #[tokio::test]
    async fn signs_records_with_correct_key_and_enforces_biometric_gate() {
        let acct = format!("acct_{}", uuid::Uuid::new_v4().simple());
        let dev = "device_fedcba9876543210";
        let keys = device_keys_summary(&acct, dev).unwrap();
        let payload = r#"{"bot_id":"bot_1","card_version":3,"mode":"approved_ahead"}"#;

        // Background signing succeeds without biometric prompt and uses background key.
        let bg = sign_record_for_device(
            &acct,
            dev,
            DOMAIN_BOT_CARD,
            payload,
            3,
            "Lower Bot powers",
            false,
        )
        .await
        .unwrap();
        assert_eq!(bg.signer_jkt, keys.background_jkt);
        let verified_bg = verify_signed_record(
            &bg.signature,
            DOMAIN_BOT_CARD,
            payload.as_bytes(),
            &keys.background_jkt,
        )
        .unwrap();
        assert_eq!(verified_bg.version, 3);

        // Biometric step-up failure refuses signing cleanly.
        biometrics::set_test_auth_outcome(Some(Err("Touch ID cancelled".into())));
        assert!(sign_record_for_device(
            &acct,
            dev,
            DOMAIN_BOT_CARD,
            payload,
            4,
            "Raise Bot powers",
            true,
        )
        .await
        .is_err());

        // Biometric step-up success signs with user_present key.
        biometrics::set_test_auth_outcome(Some(Ok(())));
        let up = sign_record_for_device(
            &acct,
            dev,
            DOMAIN_BOT_CARD,
            payload,
            4,
            "Raise Bot powers",
            true,
        )
        .await
        .unwrap();
        biometrics::set_test_auth_outcome(None);

        assert_eq!(up.signer_jkt, keys.user_present_jkt);
        assert_ne!(up.signer_jkt, keys.background_jkt);
        let verified_up = verify_signed_record(
            &up.signature,
            DOMAIN_BOT_CARD,
            payload.as_bytes(),
            &keys.user_present_jkt,
        )
        .unwrap();
        assert_eq!(verified_up.version, 4);

        // Unknown domain is refused.
        assert!(sign_record_for_device(
            &acct,
            dev,
            "misty.evil.unknown.v1",
            payload,
            1,
            "Test",
            false,
        )
        .await
        .is_err());
    }

    #[test]
    fn canonical_json_bytes_recursively_sorts_all_object_keys_compactly() {
        let unsorted: Value = serde_json::from_str(
            r#"{ "z": 1, "a": { "d": [ { "y": true, "x": null }, 2 ], "b": "hi" }, "m": [] }"#,
        )
        .unwrap();
        let canonical = canonical_json_bytes(&unsorted);
        assert_eq!(
            String::from_utf8(canonical).unwrap(),
            r#"{"a":{"b":"hi","d":[{"x":null,"y":true},2]},"m":[],"z":1}"#
        );
    }

    #[tokio::test]
    async fn signs_canonical_bytes_and_selects_user_present_key_for_security_domains() {
        let acct = format!("acct_{}", uuid::Uuid::new_v4().simple());
        let dev = "device_0011223344556677";
        let keys = device_keys_summary(&acct, dev).unwrap();

        let raw_unsorted = r#"{ "mode": "ask", "nested": { "b": 2, "a": 1 }, "bot_id": "bot_9" }"#;
        let expected_canonical = br#"{"bot_id":"bot_9","mode":"ask","nested":{"a":1,"b":2}}"#;

        // Bot card lowering (require_biometric = false) signs canonical bytes with background key.
        let card_lower = sign_record_for_device(
            &acct,
            dev,
            DOMAIN_BOT_CARD,
            raw_unsorted,
            2,
            "Lower Bot powers",
            false,
        )
        .await
        .unwrap();
        assert_eq!(card_lower.signer_jkt, keys.background_jkt);
        verify_signed_record(
            &card_lower.signature,
            DOMAIN_BOT_CARD,
            expected_canonical,
            &keys.background_jkt,
        )
        .unwrap();

        // Confirm, revoke, automation script, approval, and permission domains ALWAYS sign with user_present key,
        // even when require_biometric is false.
        for domain in [
            DOMAIN_DEVICE_CONFIRM,
            DOMAIN_DEVICE_REVOKE,
            DOMAIN_AUTOMATION_SCRIPT,
            DOMAIN_APPROVAL_ANSWER,
            DOMAIN_PERMISSIONS,
        ] {
            let signed = sign_record_for_device(
                &acct,
                dev,
                domain,
                raw_unsorted,
                1,
                "Approve security action",
                false,
            )
            .await
            .unwrap();
            assert_eq!(
                signed.signer_jkt, keys.user_present_jkt,
                "domain {domain} must always sign with user_present key"
            );
            verify_signed_record(
                &signed.signature,
                domain,
                expected_canonical,
                &keys.user_present_jkt,
            )
            .unwrap();
        }
    }

    #[test]
    fn a_card_is_signed_only_for_the_version_it_names() {
        let record = r#"{"bot_id":"study_bot","card":{"name":"Study"},"card_version":3}"#;
        assert!(check_card_record(record, 3).is_ok());
        assert!(check_card_record(record, 4).is_err());
        for other in [
            "",
            "[]",
            r#"{"card":{},"card_version":3}"#,
            r#"{"bot_id":"study_bot","card":"","card_version":3}"#,
        ] {
            assert!(check_card_record(other, 3).is_err(), "{other}");
        }
    }

    #[test]
    fn local_device_revocation_persists_in_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("misty.db"));
        assert!(!is_device_revoked_local(&store, "acct_1", "dev_stolen"));
        record_revoked_device(&store, "acct_1", "dev_stolen").unwrap();
        assert!(is_device_revoked_local(&store, "acct_1", "dev_stolen"));
        assert!(!is_device_revoked_local(&store, "acct_2", "dev_stolen"));
    }
}
