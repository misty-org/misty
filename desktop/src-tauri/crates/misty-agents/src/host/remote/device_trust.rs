//! Sealed device trust store, transitive confirmation verification, revocation
//! blocklist, and `stop_all_bots` emergency kill switch (Milestone 2).
//!
//! Replaces legacy plaintext `trusted_devices.json` + TOFU auto-trust:
//! - Stores pinned trusted devices (each with TWO named keys: `user_present_jkt`
//!   and `background_jkt`), self-key pin, and local `stop_all_bots_epoch` inside
//!   the encrypted credential vault (`misty_core::storage::keychain::secrets` via `Vault`).
//! - Persists revoked device IDs in SQLite `local_removed_devices` so the server
//!   can never resurrect a removed device.
//! - Verifies incoming device confirmation notes (`DOMAIN_DEVICE_CONFIRM`)
//!   transitively from an already-trusted device's `user_present_jkt`.
//! - Refuses unknown keys unconditionally.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use misty_core::auth::{verify_signed_record, DOMAIN_DEVICE_CONFIRM, DOMAIN_DEVICE_REVOKE};
use misty_core::storage::store::Store;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::host::remote::realtime::{Vault, SERVICE};

const TRUST_STORE_KEY_PREFIX: &str = "device-trust/v1/";
const CARD_BASELINE_KEY_PREFIX: &str = "bot-card-baseline/v1/";
const DOCUMENT_BASELINE_KEY_PREFIX: &str = "permission-baseline/v1/";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustError {
    UnknownDevice(String),
    RevokedDevice(String),
    KeyMismatch(String),
    UserPresentKeyRequired(String),
    InvalidSignature(String),
    SelfKeyMismatch,
    Storage(String),
}

impl std::fmt::Display for TrustError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownDevice(_) => write!(
                f,
                "This computer doesn't know the device yet. Confirm it in Settings on the computer, under Security."
            ),
            Self::RevokedDevice(_) => write!(
                f,
                "The device was removed from the account, so it can't use this computer."
            ),
            Self::KeyMismatch(_) => write!(
                f,
                "The device signed in again with a new key. Confirm it in Settings on this computer, under Security."
            ),
            Self::UserPresentKeyRequired(id) => write!(
                f,
                "Device '{id}' must sign this action with its user-present key, not its background key."
            ),
            Self::InvalidSignature(why) => write!(f, "Device confirmation signature invalid: {why}"),
            Self::SelfKeyMismatch => {
                write!(f, "This computer's own key does not match its sealed pin.")
            }
            Self::Storage(why) => write!(f, "Could not update sealed device trust store: {why}"),
        }
    }
}

impl std::error::Error for TrustError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedDeviceKeys {
    pub device_id: String,
    pub user_present_jkt: String,
    #[serde(default)]
    pub background_jkt: String,
    #[serde(default)]
    pub confirmed_by_device_id: String,
    #[serde(default)]
    pub confirmed_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SealedTrustState {
    self_device: Option<TrustedDeviceKeys>,
    devices: HashMap<String, TrustedDeviceKeys>,
    stop_all_bots_epoch: u64,
    bots_halted: bool,
    /// The Bots their owner confirmed again since every Bot was stopped.
    #[serde(default)]
    confirmed_again: HashSet<String>,
}

/// Payload signed under `DOMAIN_DEVICE_CONFIRM` when an existing trusted device
/// confirms a newly added device's two keys (`user_present_jkt` + `background_jkt`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceConfirmNote {
    #[serde(default, alias = "id")]
    pub confirmation_id: String,
    pub target_device_id: String,
    pub user_present_jkt: String,
    #[serde(default)]
    pub background_jkt: String,
    pub confirmed_by_device_id: String,
    pub signed_note: String,
}

/// Payload signed under `DOMAIN_DEVICE_REVOKE` when an existing trusted device
/// revokes a device.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceRevokeNote {
    #[serde(alias = "device_id")]
    pub target_device_id: String,
    pub revoked_by_device_id: String,
    pub signed_note: String,
}

/// Locked canonical sorted-key JSON payload for `misty.device.confirm.v1`:
/// `{"background_jkt":"<bg_jkt>","confirmation_id":"<id>","target_device_id":"<target_device_id>","user_present_jkt":"<up_jkt>"}`
pub fn canonical_confirm_payload(
    confirmation_id: &str,
    target_device_id: &str,
    user_present_jkt: &str,
    background_jkt: &str,
) -> Vec<u8> {
    json!({
        "background_jkt": background_jkt,
        "confirmation_id": confirmation_id,
        "target_device_id": target_device_id,
        "user_present_jkt": user_present_jkt,
    })
    .to_string()
    .into_bytes()
}

/// Locked canonical sorted-key JSON payload for `misty.device.revoke.v1`:
/// `{"target_device_id":"<target_device_id>"}`
pub fn canonical_revoke_payload(target_device_id: &str) -> Vec<u8> {
    json!({
        "target_device_id": target_device_id,
    })
    .to_string()
    .into_bytes()
}

pub struct DeviceTrust {
    account: Mutex<String>,
    vault: Arc<dyn Vault>,
    store: Store,
    state: Mutex<SealedTrustState>,
    /// The sealed store couldn't be read yet. Until it can, no device is known, every Bot stays stopped, and nothing is
    /// written over what is in it.
    unread: AtomicBool,
    removed_cache: Mutex<HashSet<String>>,
}

impl DeviceTrust {
    pub(crate) fn open(dir: &Path, account: &str, vault: Arc<dyn Vault>) -> Arc<Self> {
        let store = Store::at(dir.join("misty.db"));
        let state = read_state(&vault, account);
        let removed_cache = load_removed_devices(&store, account);
        Arc::new(Self {
            account: Mutex::new(account.to_owned()),
            vault,
            store,
            unread: AtomicBool::new(state.is_err()),
            state: Mutex::new(state.unwrap_or_default()),
            removed_cache: Mutex::new(removed_cache),
        })
    }

    pub(crate) fn account(&self) -> String {
        lock(&self.account).clone()
    }

    /// Rebinds this trust store to the authenticated account, reloading its sealed
    /// trust state and SQLite revocation blocklist so the host is never stuck on `"default"`.
    pub(crate) fn rebind_account(&self, new_account: &str) {
        let trimmed = new_account.trim();
        if trimmed.is_empty() {
            return;
        }
        // In the order `save_locked` takes them, or two threads could wait for each other forever.
        let mut state = lock(&self.state);
        let mut acct = lock(&self.account);
        if acct.as_str() == trimmed {
            return;
        }
        *acct = trimmed.to_owned();
        let loaded_state = read_state(&self.vault, trimmed);
        let loaded_removed = load_removed_devices(&self.store, trimmed);
        self.unread.store(loaded_state.is_err(), Ordering::SeqCst);
        *state = loaded_state.unwrap_or_default();
        *lock(&self.removed_cache) = loaded_removed;
    }

    /// What is sealed for this account. A store that couldn't be read is tried again.
    fn state(&self) -> MutexGuard<'_, SealedTrustState> {
        let mut state = lock(&self.state);
        if self.unread.load(Ordering::SeqCst) {
            if let Ok(kept) = read_state(&self.vault, &self.account()) {
                *state = kept;
                self.unread.store(false, Ordering::SeqCst);
            }
        }
        state
    }

    fn save_locked(&self, state: &SealedTrustState) -> Result<(), TrustError> {
        if self.unread.load(Ordering::SeqCst) {
            return Err(TrustError::Storage(
                "This computer's saved devices can't be read right now.".into(),
            ));
        }
        let acct = lock(&self.account).clone();
        let vault_slot = format!("{TRUST_STORE_KEY_PREFIX}{acct}");
        let raw = serde_json::to_string(state).map_err(|e| TrustError::Storage(e.to_string()))?;
        self.vault
            .store(SERVICE, &vault_slot, &raw)
            .map_err(TrustError::Storage)
    }

    pub(crate) fn load_verified_card_baseline(&self, bot_id: &str) -> Option<String> {
        let acct = lock(&self.account).clone();
        let slot = format!("{CARD_BASELINE_KEY_PREFIX}{acct}/{bot_id}");
        self.vault.load(SERVICE, &slot).ok().flatten()
    }

    /// The newest permission document of the owner's that counted here, so that an older one never counts again.
    pub(crate) fn load_document_baseline(&self, page: &str) -> Result<Option<String>, String> {
        let slot = format!("{DOCUMENT_BASELINE_KEY_PREFIX}{}/{page}", self.account());
        self.vault.load(SERVICE, &slot)
    }

    pub(crate) fn save_document_baseline(&self, page: &str, raw: &str) -> Result<(), String> {
        let slot = format!("{DOCUMENT_BASELINE_KEY_PREFIX}{}/{page}", self.account());
        self.vault.store(SERVICE, &slot, raw)
    }

    pub(crate) fn save_verified_card_baseline(
        &self,
        bot_id: &str,
        raw: &str,
    ) -> Result<(), TrustError> {
        let acct = lock(&self.account).clone();
        let slot = format!("{CARD_BASELINE_KEY_PREFIX}{acct}/{bot_id}");
        self.vault
            .store(SERVICE, &slot, raw)
            .map_err(TrustError::Storage)
    }

    /// Pins this computer's own device ID and named keys in the sealed store.
    /// Fails if already pinned with different keys (prevents server self-key swap).
    pub(crate) fn pin_self(
        &self,
        device_id: &str,
        user_present_jkt: &str,
        background_jkt: &str,
    ) -> Result<(), TrustError> {
        let mut state = self.state();
        if let Some(existing) = state.self_device.as_ref() {
            if existing.device_id == device_id
                && (existing.user_present_jkt != user_present_jkt
                    || (!existing.background_jkt.is_empty()
                        && !background_jkt.is_empty()
                        && existing.background_jkt != background_jkt))
            {
                return Err(TrustError::SelfKeyMismatch);
            }
        }
        let record = TrustedDeviceKeys {
            device_id: device_id.to_owned(),
            user_present_jkt: user_present_jkt.to_owned(),
            background_jkt: background_jkt.to_owned(),
            confirmed_by_device_id: device_id.to_owned(),
            confirmed_at: now_secs(),
        };
        state.self_device = Some(record.clone());
        state.devices.insert(device_id.to_owned(), record);
        self.save_locked(&state)
    }

    pub(crate) fn is_self(&self, device_id: &str) -> bool {
        self.state()
            .self_device
            .as_ref()
            .is_some_and(|own| own.device_id == device_id)
    }

    /// Whether these are the keys this computer is already known by.
    pub(crate) fn knows_self(
        &self,
        device_id: &str,
        user_present_jkt: &str,
        background_jkt: &str,
    ) -> bool {
        self.state().self_device.as_ref().is_some_and(|own| {
            own.device_id == device_id
                && own.user_present_jkt == user_present_jkt
                && (background_jkt.is_empty() || own.background_jkt == background_jkt)
        })
    }

    /// Explicitly trusts a confirmed device (used for local owner confirmation via UI/IPC).
    /// Refuses if the device was permanently removed in `local_removed_devices`.
    pub(crate) fn trust_confirmed_device(
        &self,
        device_id: String,
        user_present_jkt: String,
        background_jkt: String,
        confirmed_by: String,
    ) -> Result<(), TrustError> {
        if self.is_removed(&device_id) {
            return Err(TrustError::RevokedDevice(device_id));
        }
        let mut state = self.state();
        state.devices.insert(
            device_id.clone(),
            TrustedDeviceKeys {
                device_id,
                user_present_jkt,
                background_jkt,
                confirmed_by_device_id: confirmed_by,
                confirmed_at: now_secs(),
            },
        );
        self.save_locked(&state)
    }

    /// Transitive verification: trusts a new device ONLY if a currently-trusted
    /// non-revoked device signed a valid `DOMAIN_DEVICE_CONFIRM` note with its
    /// `user_present_jkt`, and the target device is NOT in `local_removed_devices`.
    pub(crate) fn verify_and_trust_confirmation(
        &self,
        note: &DeviceConfirmNote,
    ) -> Result<TrustedDeviceKeys, TrustError> {
        if self.is_removed(&note.target_device_id) {
            return Err(TrustError::RevokedDevice(note.target_device_id.clone()));
        }
        if self.is_removed(&note.confirmed_by_device_id) {
            return Err(TrustError::RevokedDevice(
                note.confirmed_by_device_id.clone(),
            ));
        }
        let confirmer_jkt = {
            let state = self.state();
            let confirmer = state
                .devices
                .get(&note.confirmed_by_device_id)
                .ok_or_else(|| TrustError::UnknownDevice(note.confirmed_by_device_id.clone()))?;
            if confirmer.user_present_jkt.is_empty() {
                return Err(TrustError::UserPresentKeyRequired(
                    note.confirmed_by_device_id.clone(),
                ));
            }
            confirmer.user_present_jkt.clone()
        };
        let payload = canonical_confirm_payload(
            &note.confirmation_id,
            &note.target_device_id,
            &note.user_present_jkt,
            &note.background_jkt,
        );
        verify_signed_record(
            &note.signed_note,
            DOMAIN_DEVICE_CONFIRM,
            &payload,
            &confirmer_jkt,
        )
        .map_err(|_| {
            TrustError::InvalidSignature(
                "confirmation note is not signed by a trusted device's user-present key".into(),
            )
        })?;

        let record = TrustedDeviceKeys {
            device_id: note.target_device_id.clone(),
            user_present_jkt: note.user_present_jkt.clone(),
            background_jkt: note.background_jkt.clone(),
            confirmed_by_device_id: note.confirmed_by_device_id.clone(),
            confirmed_at: now_secs(),
        };
        let mut state = self.state();
        state
            .devices
            .insert(note.target_device_id.clone(), record.clone());
        self.save_locked(&state)?;
        Ok(record)
    }

    /// Permanently revokes a device locally (persisted in SQLite `local_removed_devices`)
    /// so even if the server re-serves it, this computer refuses it unconditionally.
    pub(crate) fn revoke_device_local(&self, device_id: &str) -> Result<(), TrustError> {
        let now = now_secs() as i64;
        let conn = self
            .store
            .connect()
            .map_err(|e| TrustError::Storage(e.to_string()))?;
        let acct = lock(&self.account).clone();
        conn.execute(
            "INSERT OR REPLACE INTO local_removed_devices (account, device_id, revoked_at)
             VALUES (?1, ?2, ?3)",
            params![acct, device_id, now],
        )
        .map_err(|e| TrustError::Storage(e.to_string()))?;
        lock(&self.removed_cache).insert(device_id.to_owned());
        let mut state = self.state();
        state.devices.remove(device_id);
        self.save_locked(&state)
    }

    /// Verifies a signed `DOMAIN_DEVICE_REVOKE` note from a trusted device's
    /// `user_present_jkt` and permanently blocks the target device.
    pub(crate) fn verify_and_apply_revocation(
        &self,
        note: &DeviceRevokeNote,
    ) -> Result<(), TrustError> {
        if self.is_removed(&note.revoked_by_device_id) {
            return Err(TrustError::RevokedDevice(note.revoked_by_device_id.clone()));
        }
        let revoker_jkt = {
            let state = self.state();
            let revoker = state
                .devices
                .get(&note.revoked_by_device_id)
                .ok_or_else(|| TrustError::UnknownDevice(note.revoked_by_device_id.clone()))?;
            if revoker.user_present_jkt.is_empty() {
                return Err(TrustError::UserPresentKeyRequired(
                    note.revoked_by_device_id.clone(),
                ));
            }
            revoker.user_present_jkt.clone()
        };
        let payload = canonical_revoke_payload(&note.target_device_id);
        verify_signed_record(
            &note.signed_note,
            DOMAIN_DEVICE_REVOKE,
            &payload,
            &revoker_jkt,
        )
        .map_err(|_| {
            TrustError::InvalidSignature("revocation note signature failed verification".into())
        })?;
        self.revoke_device_local(&note.target_device_id)
    }

    pub(crate) fn is_removed(&self, device_id: &str) -> bool {
        lock(&self.removed_cache).contains(device_id)
    }

    /// Checks that `device_id` is confirmed, NOT revoked, and `jkt` matches either
    /// its pinned `user_present_jkt` or `background_jkt`. Refuses unknown keys unconditionally!
    pub(crate) fn verify_device_key(&self, device_id: &str, jkt: &str) -> Result<(), TrustError> {
        if self.is_removed(device_id) {
            return Err(TrustError::RevokedDevice(device_id.to_owned()));
        }
        let state = self.state();
        let Some(entry) = state.devices.get(device_id) else {
            return Err(TrustError::UnknownDevice(device_id.to_owned()));
        };
        let matches = (!entry.user_present_jkt.is_empty() && entry.user_present_jkt == jkt)
            || (!entry.background_jkt.is_empty() && entry.background_jkt == jkt);
        if matches {
            Ok(())
        } else {
            Err(TrustError::KeyMismatch(device_id.to_owned()))
        }
    }

    /// The user-present key this computer knows each device by. Removed devices are left out.
    pub(crate) fn trusted_keys(&self) -> std::collections::BTreeMap<String, String> {
        let known: Vec<(String, String)> = self
            .state()
            .devices
            .iter()
            .map(|(id, keys)| (id.clone(), keys.user_present_jkt.clone()))
            .collect();
        known
            .into_iter()
            .filter(|(id, _)| !self.is_removed(id))
            .collect()
    }

    /// Strictly requires a trusted, non-revoked device's `user_present_jkt` (refusing
    /// `background_jkt`). Used for Bot card verification, script approvals, and approval answers.
    pub(crate) fn user_present_key_of(&self, device_id: &str) -> Result<String, TrustError> {
        if self.is_removed(device_id) {
            return Err(TrustError::RevokedDevice(device_id.to_owned()));
        }
        let state = self.state();
        let Some(entry) = state.devices.get(device_id) else {
            return Err(TrustError::UnknownDevice(device_id.to_owned()));
        };
        if entry.user_present_jkt.is_empty() {
            return Err(TrustError::UserPresentKeyRequired(device_id.to_owned()));
        }
        Ok(entry.user_present_jkt.clone())
    }

    /// Returns a trusted, non-revoked device's `background_jkt` (used strictly for verified
    /// non-elevating Bot card downgrades).
    pub(crate) fn background_key_of(&self, device_id: &str) -> Result<String, TrustError> {
        if self.is_removed(device_id) {
            return Err(TrustError::RevokedDevice(device_id.to_owned()));
        }
        let state = self.state();
        let Some(entry) = state.devices.get(device_id) else {
            return Err(TrustError::UnknownDevice(device_id.to_owned()));
        };
        if entry.background_jkt.is_empty() {
            return Err(TrustError::KeyMismatch(device_id.to_owned()));
        }
        Ok(entry.background_jkt.clone())
    }

    /// Bumps the local `stop_all_bots_epoch` and marks Bots halted immediately,
    /// working even when the Misty server is completely unreachable.
    pub(crate) fn bump_stop_all_bots_epoch(&self) -> Result<u64, TrustError> {
        let mut state = self.state();
        state.stop_all_bots_epoch = state.stop_all_bots_epoch.saturating_add(1);
        state.bots_halted = true;
        state.confirmed_again.clear();
        let epoch = state.stop_all_bots_epoch;
        self.save_locked(&state)?;
        Ok(epoch)
    }

    /// The owner signed a new card for this Bot after every Bot was stopped, so this one may work again.
    pub(crate) fn confirm_again(&self, bot_id: &str) -> Result<(), TrustError> {
        let mut state = self.state();
        state.confirmed_again.insert(bot_id.to_owned());
        self.save_locked(&state)
    }

    pub(crate) fn stop_all_bots_epoch(&self) -> u64 {
        self.state().stop_all_bots_epoch
    }

    /// Every Bot was stopped here, and at least the ones not confirmed again since then stay stopped.
    pub(crate) fn bots_halted(&self) -> bool {
        let state = self.state();
        state.bots_halted || self.unread.load(Ordering::SeqCst)
    }

    /// Whether this Bot stays stopped until its owner confirms it again.
    pub(crate) fn bot_halted(&self, bot_id: &str) -> bool {
        let state = self.state();
        self.unread.load(Ordering::SeqCst)
            || (state.bots_halted && !state.confirmed_again.contains(bot_id))
    }

    pub fn snapshot(&self) -> Value {
        let state = self.state();
        let removed: Vec<String> = lock(&self.removed_cache).iter().cloned().collect();
        json!({
            "self_device": state.self_device,
            "trusted_count": state.devices.len(),
            "removed_devices": removed,
            "stop_all_bots_epoch": state.stop_all_bots_epoch,
            "bots_halted": state.bots_halted,
        })
    }
}

fn read_state(vault: &Arc<dyn Vault>, account: &str) -> Result<SealedTrustState, String> {
    let kept = vault
        .load(SERVICE, &format!("{TRUST_STORE_KEY_PREFIX}{account}"))
        .inspect_err(|error| tracing::warn!(%error, "the saved devices can't be read"))?;
    Ok(kept
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

fn load_removed_devices(store: &Store, account: &str) -> HashSet<String> {
    let Ok(conn) = store.connect() else {
        return HashSet::new();
    };
    let Ok(mut stmt) =
        conn.prepare("SELECT device_id FROM local_removed_devices WHERE account = ?1")
    else {
        return HashSet::new();
    };
    stmt.query_map(params![account], |row| row.get::<_, String>(0))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::remote::realtime::MemoryVault;
    use misty_core::auth::ProofKey;

    #[test]
    fn refuses_unknown_keys_verifies_transitive_confirmation_and_blocks_revoked_devices() {
        let dir = tempfile::tempdir().unwrap();
        let vault: Arc<dyn Vault> = Arc::new(MemoryVault::new());
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault.clone());

        let mac_up = ProofKey::generate().unwrap();
        let mac_bg = ProofKey::generate().unwrap();
        let phone_up = ProofKey::generate().unwrap();
        let phone_bg = ProofKey::generate().unwrap();
        let stranger = ProofKey::generate().unwrap();

        // Unknown device is refused unconditionally (no TOFU!).
        assert!(matches!(
            trust.verify_device_key("dev_phone", phone_up.thumbprint()),
            Err(TrustError::UnknownDevice(_))
        ));

        // Pin self (Mac) with two named keys.
        trust
            .pin_self("dev_mac", mac_up.thumbprint(), mac_bg.thumbprint())
            .unwrap();
        assert!(trust
            .verify_device_key("dev_mac", mac_up.thumbprint())
            .is_ok());
        assert!(trust
            .verify_device_key("dev_mac", mac_bg.thumbprint())
            .is_ok());
        // Attempting to swap self key fails closed.
        assert!(matches!(
            trust.pin_self("dev_mac", stranger.thumbprint(), mac_bg.thumbprint()),
            Err(TrustError::SelfKeyMismatch)
        ));

        // Background key CANNOT confirm a new device — must be user_present_jkt!
        let payload = canonical_confirm_payload(
            "conf_1",
            "dev_phone",
            phone_up.thumbprint(),
            phone_bg.thumbprint(),
        );
        assert_eq!(
            String::from_utf8(payload.clone()).unwrap(),
            format!(
                r#"{{"background_jkt":"{}","confirmation_id":"conf_1","target_device_id":"dev_phone","user_present_jkt":"{}"}}"#,
                phone_bg.thumbprint(),
                phone_up.thumbprint(),
            )
        );
        let bg_sig = mac_bg
            .sign_record(DOMAIN_DEVICE_CONFIRM, &payload, 1, now_secs())
            .unwrap();
        assert!(trust
            .verify_and_trust_confirmation(&DeviceConfirmNote {
                confirmation_id: "conf_1".into(),
                target_device_id: "dev_phone".into(),
                user_present_jkt: phone_up.thumbprint().into(),
                background_jkt: phone_bg.thumbprint().into(),
                confirmed_by_device_id: "dev_mac".into(),
                signed_note: bg_sig,
            })
            .is_err());

        // User-present key transitively confirms phone with both keys.
        let up_sig = mac_up
            .sign_record(DOMAIN_DEVICE_CONFIRM, &payload, 1, now_secs())
            .unwrap();
        trust
            .verify_and_trust_confirmation(&DeviceConfirmNote {
                confirmation_id: "conf_1".into(),
                target_device_id: "dev_phone".into(),
                user_present_jkt: phone_up.thumbprint().into(),
                background_jkt: phone_bg.thumbprint().into(),
                confirmed_by_device_id: "dev_mac".into(),
                signed_note: up_sig.clone(),
            })
            .unwrap();
        assert!(trust
            .verify_device_key("dev_phone", phone_up.thumbprint())
            .is_ok());
        assert!(trust
            .verify_device_key("dev_phone", phone_bg.thumbprint())
            .is_ok());

        // Revoke phone via signed note; even if server replays confirmation, phone stays blocked!
        let revoke_payload = canonical_revoke_payload("dev_phone");
        assert_eq!(
            String::from_utf8(revoke_payload.clone()).unwrap(),
            r#"{"target_device_id":"dev_phone"}"#
        );
        let revoke_sig = mac_up
            .sign_record(DOMAIN_DEVICE_REVOKE, &revoke_payload, 1, now_secs())
            .unwrap();
        trust
            .verify_and_apply_revocation(&DeviceRevokeNote {
                target_device_id: "dev_phone".into(),
                revoked_by_device_id: "dev_mac".into(),
                signed_note: revoke_sig,
            })
            .unwrap();
        assert!(matches!(
            trust.verify_device_key("dev_phone", phone_up.thumbprint()),
            Err(TrustError::RevokedDevice(_))
        ));
        assert!(matches!(
            trust.verify_and_trust_confirmation(&DeviceConfirmNote {
                confirmation_id: "conf_1".into(),
                target_device_id: "dev_phone".into(),
                user_present_jkt: phone_up.thumbprint().into(),
                background_jkt: phone_bg.thumbprint().into(),
                confirmed_by_device_id: "dev_mac".into(),
                signed_note: up_sig,
            }),
            Err(TrustError::RevokedDevice(_))
        ));

        // Reloading from SQLite + sealed vault preserves removed blocklist and stop epoch,
        // and rebinding from "default" switches cleanly to the real account's sealed state.
        let epoch = trust.bump_stop_all_bots_epoch().unwrap();
        assert_eq!(epoch, 1);
        let rebound = DeviceTrust::open(dir.path(), "default", vault);
        assert!(!rebound.is_removed("dev_phone"));
        assert_eq!(rebound.stop_all_bots_epoch(), 0);
        rebound.rebind_account("owner_1");
        assert!(rebound.is_removed("dev_phone"));
        assert_eq!(rebound.stop_all_bots_epoch(), 1);
        assert!(rebound.bots_halted());
    }

    /// A keychain that can't be read for a while, as right after the computer started.
    struct Shut {
        kept: MemoryVault,
        shut: AtomicBool,
    }

    impl Vault for Shut {
        fn load(&self, service: &str, account: &str) -> Result<Option<String>, String> {
            if self.shut.load(Ordering::SeqCst) {
                return Err("the keychain is locked".into());
            }
            self.kept.load(service, account)
        }
        fn store(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
            self.kept.store(service, account, value)
        }
        fn delete(&self, service: &str, account: &str) -> Result<(), String> {
            self.kept.delete(service, account)
        }
    }

    #[test]
    fn what_cannot_be_read_yet_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Arc::new(Shut {
            kept: MemoryVault::new(),
            shut: AtomicBool::new(false),
        });
        let up = ProofKey::generate().unwrap();
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault.clone());
        trust.pin_self("dev_mac", up.thumbprint(), "").unwrap();
        trust.bump_stop_all_bots_epoch().unwrap();

        vault.shut.store(true, Ordering::SeqCst);
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault.clone());
        // Nobody is trusted and no Bot works while the keychain is locked.
        assert!(trust.user_present_key_of("dev_mac").is_err());
        assert!(trust.bots_halted() && trust.bot_halted("bot_1"));
        assert!(trust.pin_self("dev_mac", up.thumbprint(), "").is_err());
        assert!(trust.confirm_again("bot_1").is_err());

        vault.shut.store(false, Ordering::SeqCst);
        assert_eq!(
            trust.user_present_key_of("dev_mac").unwrap(),
            up.thumbprint()
        );
        assert_eq!(trust.stop_all_bots_epoch(), 1);
        assert!(trust.bot_halted("bot_1"));
    }
}
