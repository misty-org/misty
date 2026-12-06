use bip39::{Language, Mnemonic};
use crypto_box::{PublicKey, SecretKey};
use ed25519_dalek::{Signer, SigningKey};
use hkdf::Hkdf;
use rand::Rng;
use sha2::Sha256;
use zeroize::Zeroizing;

use super::seal::ProjectKey;
use super::trust::{Certificate, SIGNER_RECOVERY};

pub const WORDS: usize = 24;
const SEALED_DOMAIN: &[u8; 4] = b"MSK2";
pub const RESTART_DOMAIN: &str = "misty.project-key-restart.v1";

pub fn restart_record(user_id: &str, project_id: &str, device_id: &str, device_key: &[u8], generation: u64, epoch: u64, previous_epoch: u64) -> Vec<u8> {
    let mut record = Vec::new();
    for part in [RESTART_DOMAIN.as_bytes(), user_id.as_bytes(), project_id.as_bytes(), device_id.as_bytes(), device_key] {
        record.extend_from_slice(&(part.len() as u32).to_be_bytes());
        record.extend_from_slice(part);
    }
    for number in [generation, epoch, previous_epoch] {
        record.extend_from_slice(&number.to_be_bytes());
    }
    record
}

fn sealed_plain(project_id: &str, key: &ProjectKey) -> Zeroizing<Vec<u8>> {
    let mut plain = Zeroizing::new(Vec::with_capacity(4 + 4 + project_id.len() + 8 + 32));
    plain.extend_from_slice(SEALED_DOMAIN);
    plain.extend_from_slice(&(project_id.len() as u32).to_be_bytes());
    plain.extend_from_slice(project_id.as_bytes());
    plain.extend_from_slice(&key.epoch.to_be_bytes());
    plain.extend_from_slice(&key.secret_bytes());
    plain
}

pub struct RecoveryKey {
    entropy: Zeroizing<[u8; 32]>,
}

impl RecoveryKey {
    pub fn generate() -> Self {
        let mut entropy = [0u8; 32];
        rand::rng().fill_bytes(&mut entropy);
        Self { entropy: Zeroizing::new(entropy) }
    }

    pub fn from_words(words: &str) -> Option<Self> {
        let normalized = words.split_whitespace().map(str::to_lowercase).collect::<Vec<_>>().join(" ");
        let mnemonic = Mnemonic::parse_in_normalized(Language::English, &normalized).ok()?;
        let entropy = Zeroizing::new(mnemonic.to_entropy());
        let entropy: [u8; 32] = entropy.as_slice().try_into().ok()?;
        Some(Self { entropy: Zeroizing::new(entropy) })
    }

    pub fn words(&self) -> Zeroizing<String> {
        let mnemonic = Mnemonic::from_entropy_in(Language::English, self.entropy.as_ref()).expect("32 bytes is a valid BIP-39 length");
        Zeroizing::new(mnemonic.to_string())
    }

    fn derive(&self, label: &str) -> Zeroizing<[u8; 32]> {
        let hk = Hkdf::<Sha256>::new(Some(b"misty recovery key v1"), self.entropy.as_ref());
        let mut out = Zeroizing::new([0u8; 32]);
        hk.expand(label.as_bytes(), out.as_mut()).expect("32 bytes is a valid HKDF length");
        out
    }

    fn signing(&self) -> SigningKey {
        SigningKey::from_bytes(&self.derive("signing"))
    }

    fn sealing(&self) -> SecretKey {
        SecretKey::from_bytes(*self.derive("sealing"))
    }

    pub fn signing_public(&self) -> [u8; 32] {
        self.signing().verifying_key().to_bytes()
    }

    pub fn sealing_public(&self) -> [u8; 32] {
        *self.sealing().public_key().as_bytes()
    }

    pub fn confirm(&self, user_id: &str, device_id: &str, device_key: [u8; 32], created_ms: u64) -> (Vec<u8>, Vec<u8>) {
        let cert = Certificate {
            user_id: user_id.into(),
            device_id: device_id.into(),
            public_key: device_key,
            signer_kind: SIGNER_RECOVERY.into(),
            signer_id: String::new(),
            created_ms,
        };
        let raw = cert.bytes();
        let signature = self.signing().sign(&raw).to_bytes().to_vec();
        (raw, signature)
    }

    pub fn sign_restart(&self, record: &[u8]) -> Vec<u8> {
        self.signing().sign(record).to_bytes().to_vec()
    }

    pub fn open(&self, project_id: &str, sealed: &[u8]) -> Option<ProjectKey> {
        let plain = Zeroizing::new(self.sealing().unseal(sealed).ok()?);
        let head = 4 + 4 + project_id.len();
        if plain.len() != head + 8 + 32 || &plain[..4] != SEALED_DOMAIN {
            return None;
        }
        if u32::from_be_bytes(plain[4..8].try_into().ok()?) as usize != project_id.len() || &plain[8..head] != project_id.as_bytes() {
            return None;
        }
        let epoch = u64::from_be_bytes(plain[head..head + 8].try_into().ok()?);
        let secret: [u8; 32] = plain[head + 8..].try_into().ok()?;
        Some(ProjectKey::new(epoch, secret))
    }
}

pub fn seal_for_recovery(sealing_public: &[u8; 32], project_id: &str, key: &ProjectKey) -> Option<Vec<u8>> {
    PublicKey::from(*sealing_public).seal(&mut rand_core_06(), &sealed_plain(project_id, key)).ok()
}

fn rand_core_06() -> crypto_box::aead::OsRng {
    crypto_box::aead::OsRng
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_repo::trust::verify;

    #[test]
    fn the_words_bring_back_the_same_keys_and_open_what_was_sealed() {
        let key = RecoveryKey::generate();
        let words = key.words();
        assert_eq!(words.split_whitespace().count(), WORDS);
        let again = RecoveryKey::from_words(&words.to_uppercase()).unwrap();
        assert_eq!(again.signing_public(), key.signing_public());
        assert_eq!(again.sealing_public(), key.sealing_public());
        let project_key = ProjectKey::new(5, [3; 32]);
        let sealed = seal_for_recovery(&key.sealing_public(), "prj", &project_key).unwrap();
        let opened = again.open("prj", &sealed).unwrap();
        assert_eq!((opened.epoch, opened.secret_bytes()), (5, [3; 32]));
        assert!(again.open("prj_other", &sealed).is_none(), "a sealed key opened for another project");
        let record = restart_record("usr", "prj", "dev_new", &[7; 32], 1, 4, 3);
        assert!(verify(&key.signing_public(), &record, &again.sign_restart(&record)));
        assert!(RecoveryKey::generate().open("prj", &sealed).is_none());
        let (cert, signature) = again.confirm("usr", "dev_new", [7; 32], 1);
        assert!(verify(&key.signing_public(), &cert, &signature));
        let mut wrong: Vec<&str> = words.split_whitespace().collect();
        wrong.swap(0, 1);
        assert!(RecoveryKey::from_words(&wrong.join(" ")).is_none_or(|other| other.signing_public() != key.signing_public()));
    }

    #[test]
    fn a_restart_record_matches_the_servers_encoding() {
        let record = restart_record("usr_a", "prj_a", "dev_a", &[7; 32], 1, 4, 3);
        assert_eq!(
            hex::encode(record),
            "0000001c6d697374792e70726f6a6563742d6b65792d726573746172742e7631000000057573725f610000000570726a5f61000000056465765f61000000200707070707070707070707070707070707070707070707070707070707070707000000000000000100000000000000040000000000000003"
        );
    }
}
