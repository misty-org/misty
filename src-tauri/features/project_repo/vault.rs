use std::collections::BTreeMap;

use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::Rng;
use rusqlite::{params, OptionalExtension};
use zeroize::Zeroizing;

use super::keys::{KeyError, Lineage, Provider};
use super::seal::{KeyRing, ProjectKey};
use super::trust::Pins;

const VAULT_SERVICE: &str = "com.misty.projects.state";
const LOCAL_DOMAIN: &[u8] = b"misty local project state v1";
const LINEAGE_MAGIC: &[u8; 8] = b"MSTYGEN1";

pub struct Vault {
    store: database::store::Store,
    account: String,
    key: Zeroizing<[u8; 32]>,
}

#[derive(Default)]
pub struct EpochKeys(pub BTreeMap<u64, Zeroizing<[u8; 32]>>);

impl KeyRing for EpochKeys {
    fn key(&self, epoch: u64) -> Option<ProjectKey> {
        self.0.get(&epoch).map(|secret| ProjectKey::new(epoch, **secret))
    }
}

impl EpochKeys {
    fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        let mut out = Zeroizing::new(Vec::with_capacity(self.0.len() * 40));
        for (epoch, secret) in &self.0 {
            out.extend_from_slice(&epoch.to_be_bytes());
            out.extend_from_slice(secret.as_ref());
        }
        out
    }

    fn from_bytes(raw: &[u8]) -> Result<Self, KeyError> {
        if !raw.len().is_multiple_of(40) {
            return Err(KeyError::Damaged);
        }
        let mut keys = BTreeMap::new();
        for chunk in raw.chunks_exact(40) {
            let epoch = u64::from_be_bytes(chunk[..8].try_into().map_err(|_| KeyError::Damaged)?);
            let secret: [u8; 32] = chunk[8..].try_into().map_err(|_| KeyError::Damaged)?;
            keys.insert(epoch, Zeroizing::new(secret));
        }
        Ok(Self(keys))
    }

    pub fn insert(&mut self, key: &ProjectKey) {
        self.0.insert(key.epoch, Zeroizing::new(key.secret_bytes()));
    }

    pub fn newest(&self) -> Option<ProjectKey> {
        self.0.iter().next_back().map(|(epoch, secret)| ProjectKey::new(*epoch, **secret))
    }

    pub fn oldest(&self) -> Option<ProjectKey> {
        self.0.iter().next().map(|(epoch, secret)| ProjectKey::new(*epoch, **secret))
    }
}

#[derive(Default)]
pub struct GroupState {
    pub provider: Provider,
    pub keys: EpochKeys,
    pub cursor: i64,
    pub lineage: Lineage,
}

fn state_bytes(state: &GroupState) -> Zeroizing<Vec<u8>> {
    let provider = state.provider.to_bytes();
    if state.lineage == Lineage::default() {
        return provider;
    }
    let mut out = Zeroizing::new(Vec::with_capacity(provider.len() + 24));
    out.extend_from_slice(LINEAGE_MAGIC);
    out.extend_from_slice(&state.lineage.generation.to_be_bytes());
    out.extend_from_slice(&state.lineage.base.to_be_bytes());
    out.extend_from_slice(&provider);
    out
}

fn state_from_bytes(raw: &[u8]) -> Result<(Provider, Lineage), KeyError> {
    let Some(rest) = raw.strip_prefix(LINEAGE_MAGIC.as_slice()) else {
        return Ok((Provider::from_bytes(raw)?, Lineage::default()));
    };
    if rest.len() < 16 {
        return Err(KeyError::Damaged);
    }
    let generation = u64::from_be_bytes(rest[..8].try_into().map_err(|_| KeyError::Damaged)?);
    let base = u64::from_be_bytes(rest[8..16].try_into().map_err(|_| KeyError::Damaged)?);
    if generation == 0 {
        return Err(KeyError::Damaged);
    }
    Ok((Provider::from_bytes(&rest[16..])?, Lineage { generation, base }))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

impl Vault {
    pub fn open(store: database::store::Store, account: &str, device: &str) -> Result<Self, String> {
        let scope = format!("{account}:{device}");
        let key = match crate::account::credential_store::load(VAULT_SERVICE, &scope).map_err(|error| error.to_string())? {
            Some(encoded) => {
                let raw = Zeroizing::new(STANDARD_NO_PAD.decode(encoded).map_err(|_| "This computer's Project keys are damaged.".to_string())?);
                let key: [u8; 32] = raw.as_slice().try_into().map_err(|_| "This computer's Project keys are damaged.".to_string())?;
                key
            }
            None => {
                let mut key = [0u8; 32];
                rand::rng().fill_bytes(&mut key);
                crate::account::credential_store::store(VAULT_SERVICE, &scope, &STANDARD_NO_PAD.encode(key))
                    .map_err(|error| error.to_string())?;
                key
            }
        };
        Ok(Self { store, account: account.to_owned(), key: Zeroizing::new(key) })
    }

    #[cfg(test)]
    pub fn in_memory(store: database::store::Store, account: &str, key: [u8; 32]) -> Self {
        Self { store, account: account.to_owned(), key: Zeroizing::new(key) }
    }

    fn binding(&self, what: &str, project_id: &str) -> Vec<u8> {
        let mut aad = LOCAL_DOMAIN.to_vec();
        for part in [self.account.as_str(), what, project_id] {
            aad.push(0);
            aad.extend_from_slice(part.as_bytes());
        }
        aad
    }

    fn seal(&self, what: &str, project_id: &str, plain: &[u8]) -> Result<Vec<u8>, String> {
        let mut nonce = [0u8; 24];
        rand::rng().fill_bytes(&mut nonce);
        let cipher = XChaCha20Poly1305::new(self.key.as_ref().into());
        let sealed = cipher
            .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: &self.binding(what, project_id) })
            .map_err(|_| "Couldn't seal the Project's keys.".to_string())?;
        Ok([nonce.as_slice(), sealed.as_slice()].concat())
    }

    fn open_sealed(&self, what: &str, project_id: &str, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        if sealed.len() < 24 {
            return Err("This computer's Project keys are damaged.".into());
        }
        let cipher = XChaCha20Poly1305::new(self.key.as_ref().into());
        cipher
            .decrypt(XNonce::from_slice(&sealed[..24]), Payload { msg: &sealed[24..], aad: &self.binding(what, project_id) })
            .map(Zeroizing::new)
            .map_err(|_| "This computer's Project keys are damaged.".into())
    }

    pub fn load(&self, project_id: &str) -> Result<Option<GroupState>, String> {
        let connection = self.store.connect().map_err(|error| error.to_string())?;
        let row: Option<(Vec<u8>, Vec<u8>, i64)> = connection
            .query_row(
                "SELECT state, keys, cursor FROM project_key_groups WHERE account = ?1 AND project_id = ?2",
                params![self.account, project_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        let Some((state, keys, cursor)) = row else {
            return Ok(None);
        };
        let (provider, lineage) = state_from_bytes(&self.open_sealed("state", project_id, &state)?).map_err(|error| error.to_string())?;
        let keys = EpochKeys::from_bytes(&self.open_sealed("keys", project_id, &keys)?).map_err(|error| error.to_string())?;
        Ok(Some(GroupState { provider, keys, cursor, lineage }))
    }

    pub fn save(&self, project_id: &str, state: &GroupState) -> Result<(), String> {
        let sealed_state = self.seal("state", project_id, &state_bytes(state))?;
        let sealed_keys = self.seal("keys", project_id, &state.keys.to_bytes())?;
        let connection = self.store.connect().map_err(|error| error.to_string())?;
        connection
            .execute(
                "INSERT INTO project_key_groups (account, project_id, state, keys, cursor, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(account, project_id) DO UPDATE SET state = excluded.state, keys = excluded.keys,
                     cursor = excluded.cursor, updated_at = excluded.updated_at",
                params![self.account, project_id, sealed_state, sealed_keys, state.cursor, now_ms()],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    pub fn forget(&self, project_id: &str) -> Result<(), String> {
        let connection = self.store.connect().map_err(|error| error.to_string())?;
        connection
            .execute("DELETE FROM project_key_groups WHERE account = ?1 AND project_id = ?2", params![self.account, project_id])
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    pub fn pins(&self) -> Result<Pins, String> {
        let connection = self.store.connect().map_err(|error| error.to_string())?;
        let sealed: Option<Vec<u8>> = connection
            .query_row("SELECT pins FROM project_trust_pins WHERE account = ?1", params![self.account], |row| row.get(0))
            .optional()
            .map_err(|error| error.to_string())?;
        let Some(sealed) = sealed else {
            return Ok(Pins::default());
        };
        let raw = self.open_sealed("pins", "", &sealed)?;
        let value: serde_json::Value = serde_json::from_slice(&raw).map_err(|error| error.to_string())?;
        let mut pins = Pins::default();
        for (user, keys) in value["trusted"].as_object().into_iter().flatten() {
            let set = keys
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|key| key.as_str().and_then(|key| hex::decode(key).ok()).and_then(|key| key.try_into().ok()))
                .collect();
            pins.trusted.insert(user.clone(), set);
        }
        for (user, key) in value["recovery"].as_object().into_iter().flatten() {
            if let Some(key) = key.as_str().and_then(|key| hex::decode(key).ok()).and_then(|key| key.try_into().ok()) {
                pins.recovery.insert(user.clone(), key);
            }
        }
        Ok(pins)
    }

    pub fn save_pins(&self, pins: &Pins) -> Result<(), String> {
        let value = serde_json::json!({
            "trusted": pins.trusted.iter().map(|(user, keys)| (user.clone(), keys.iter().map(hex::encode).collect::<Vec<_>>())).collect::<BTreeMap<_, _>>(),
            "recovery": pins.recovery.iter().map(|(user, key)| (user.clone(), hex::encode(key))).collect::<BTreeMap<_, _>>(),
        });
        let sealed = self.seal("pins", "", value.to_string().as_bytes())?;
        let connection = self.store.connect().map_err(|error| error.to_string())?;
        connection
            .execute(
                "INSERT INTO project_trust_pins (account, pins) VALUES (?1, ?2)
                 ON CONFLICT(account) DO UPDATE SET pins = excluded.pins",
                params![self.account, sealed],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_round_trips_and_is_bound_to_its_project_and_account() {
        let dir = tempfile::tempdir().unwrap();
        let store = database::store::Store::at(dir.path().join("misty.db"));
        let vault = Vault::in_memory(store.clone(), "acct", [4; 32]);
        let mut keys = EpochKeys::default();
        keys.insert(&ProjectKey::new(3, [9; 32]));
        vault.save("prj_a", &GroupState { provider: Provider::default(), keys, cursor: 7, lineage: Lineage { generation: 2, base: 9 } }).unwrap();
        let loaded = vault.load("prj_a").unwrap().unwrap();
        assert_eq!(loaded.cursor, 7);
        assert_eq!(loaded.lineage, Lineage { generation: 2, base: 9 });
        assert_eq!(loaded.keys.newest().unwrap().epoch, 3);
        assert!(vault.load("prj_b").unwrap().is_none());
        let other = Vault::in_memory(store.clone(), "acct", [5; 32]);
        assert!(other.load("prj_a").is_err());
        let connection = store.connect().unwrap();
        connection
            .execute("UPDATE project_key_groups SET project_id = 'prj_c' WHERE project_id = 'prj_a'", [])
            .unwrap();
        assert!(vault.load("prj_c").is_err(), "a sealed state moved to another project opened");
        let mut pins = Pins::default();
        pins.trusted.insert("usr".into(), [[1u8; 32]].into());
        vault.save_pins(&pins).unwrap();
        assert_eq!(vault.pins().unwrap(), pins);
    }
}
