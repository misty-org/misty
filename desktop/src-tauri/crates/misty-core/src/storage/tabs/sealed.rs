//! Opens files that older versions of Misty sealed, so they can be saved again as plain records.
use aes_gcm::{
    aead::{Aead, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use hkdf::Hkdf;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::storage::tabs::{Error, Result};

const SERVICE: &str = "com.mistysys.desktop";
const DEVICE: &str = "d32b3d14-d7b6-4d4c-a674-d36bb5aefb74";
const NONCE: usize = 12;

/// The key an older version kept for one sealed file.
pub struct OldKey {
    pub(crate) name: String,
    pub(crate) bytes: [u8; 32],
}

fn load(name: String) -> Result<Option<OldKey>> {
    let Some(text) =
        crate::storage::keychain::load(SERVICE, &name).map_err(|_| Error::SecureStorage)?
    else {
        return Ok(None);
    };
    let bytes = hex::decode(text).map_err(|_| Error::SecureStorage)?;
    // Recovery keys carry a leading version byte.
    let bytes = bytes[bytes.len().saturating_sub(32)..]
        .try_into()
        .map_err(|_| Error::SecureStorage)?;
    Ok(Some(OldKey { name, bytes }))
}

impl OldKey {
    pub(crate) fn forget(&self) {
        let _ = crate::storage::keychain::delete(SERVICE, &self.name);
    }

    fn open(&self, key: &[u8; 32], nonce: &[u8], sealed: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
        if nonce.len() != NONCE {
            return Err(Error::Invalid);
        }
        Aes256Gcm::new_from_slice(key)
            .map_err(|_| Error::Invalid)?
            .decrypt(Nonce::from_slice(nonce), Payload { msg: sealed, aad })
            .map_err(|_| Error::Unlock)
    }

    pub(crate) fn open_record(
        &self,
        profile: &str,
        collection: &str,
        id: &str,
        sealed: &[u8],
    ) -> Result<Vec<u8>> {
        if sealed.len() < NONCE {
            return Err(Error::Invalid);
        }
        let aad = serde_json::to_vec(&("misty.local-record.v1", profile, collection, id))?;
        let (nonce, sealed) = sealed.split_at(NONCE);
        self.open(&self.bytes, nonce, sealed, &aad)
    }
}

pub fn records_key(identity: &str) -> Result<Option<OldKey>> {
    load(format!("local-records:v1:{identity}"))
}

#[derive(Deserialize)]
struct Envelope {
    nonce: String,
    ciphertext: String,
}

/// A sealed workspace recovery file and the account it was bound to.
pub struct OldRecovery {
    pub(crate) key: OldKey,
    pub(crate) deployment: String,
    pub(crate) account: String,
}

fn recovery_name(deployment: &str, account: &str) -> Result<String> {
    let digest = Sha256::digest(serde_json::to_vec(&(deployment, account, DEVICE))?);
    Ok(format!("workspace-recovery:v1:{}", hex::encode(digest)))
}

pub fn recovery_key(deployment: &str, account: &str) -> Result<Option<OldRecovery>> {
    Ok(
        load(recovery_name(deployment, account)?)?.map(|key| OldRecovery {
            key,
            deployment: deployment.into(),
            account: account.into(),
        }),
    )
}

impl OldRecovery {
    pub(crate) fn open(&self, record: &str, envelope: &str) -> Result<String> {
        let envelope: Envelope = serde_json::from_str(envelope)?;
        let info = serde_json::to_vec(&("misty.sync.local-key.v1", (DEVICE, DEVICE)))?;
        let mut key = [0; 32];
        Hkdf::<Sha256>::new(Some(b"misty.sync.hkdf.v1"), &self.key.bytes)
            .expand(&info, &mut key)
            .map_err(|_| Error::Invalid)?;
        let aad = serde_json::to_vec(&(
            "misty.sync.local-record.v1",
            &self.deployment,
            &self.account,
            DEVICE,
            (DEVICE, record),
        ))?;
        let decode = |text: &str| STANDARD.decode(text).map_err(|_| Error::Invalid);
        let plain = self.key.open(
            &key,
            &decode(&envelope.nonce)?,
            &decode(&envelope.ciphertext)?,
            &aad,
        )?;
        String::from_utf8(plain).map_err(|_| Error::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::tabs::recovery::RecoveryStore;

    /// Files written by the last version that sealed them.
    #[test]
    fn a_workspace_an_older_version_sealed_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.sqlite");
        let raw = rusqlite::Connection::open(&path).unwrap();
        raw.execute_batch(
            r#"CREATE TABLE recovery_identity(singleton INTEGER PRIMARY KEY, proof TEXT NOT NULL);
            CREATE TABLE recovery_records(record_key TEXT PRIMARY KEY, revision INTEGER NOT NULL, envelope TEXT NOT NULL);
            INSERT INTO recovery_records VALUES('workspace',3,'{"version":1,"nonce":"jVWJ1n134O+P6gCs","ciphertext":"aj4n0GjvvQR+I6NBWEwEvhZGXjuyptppS8c="}');"#,
        )
        .unwrap();
        drop(raw);
        let pending = dir.path().join("recovery-pending");
        std::fs::create_dir(&pending).unwrap();
        std::fs::write(
            pending.join(format!("{}.slot", hex::encode(Sha256::digest("notes")))),
            r#"{"key":"notes","base":2,"envelope":{"version":1,"nonce":"j5XlqPghwMlsY+2p","ciphertext":"odh+M3lGzRO2SYRaUbHcdTEKZtfpMka2v6YLGA=="}}"#,
        )
        .unwrap();
        let old = |byte| {
            move || {
                Ok(Some(OldRecovery {
                    key: OldKey {
                        name: "test-old-recovery".into(),
                        bytes: [byte; 32],
                    },
                    deployment: "https://example.test".into(),
                    account: "owner".into(),
                }))
            }
        };
        assert!(RecoveryStore::open(&path, || Ok(None)).is_err());
        assert!(RecoveryStore::open(&path, old(8)).is_err());
        let store = RecoveryStore::open(&path, old(7)).unwrap();
        let saved = store.read("workspace").unwrap().unwrap();
        assert_eq!((saved.revision, saved.value.as_str()), (3, "saved work"));
        drop(store);
        let store = RecoveryStore::open(&path, || panic!("converted once")).unwrap();
        assert_eq!(
            store.read("workspace").unwrap().unwrap().value,
            "saved work"
        );
    }
}
