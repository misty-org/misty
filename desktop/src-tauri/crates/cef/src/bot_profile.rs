#![allow(
    clippy::disallowed_methods,
    reason = "misty-cef is a standalone browser engine crate that seals Bot profile vaults strictly inside Misty's own profiles_root/bot-vaults directory with sanitized ASCII identifiers"
)]
//! Per-Bot isolated CEF browser profiles and encrypted cookie/site-storage vault.
//!
//! Every Bot profile runs in an in-memory `CefRequestContext` (`private-bot-*` or
//! `private-openweb-*`) so Chrome extensions NEVER load into Bot tabs.
//!
//! - `BotBrowserProfileKind::MySites { bot_id }`: dedicated per-Bot in-memory
//!   profile (`private-bot-<bot_id>`) paired with AES-256-GCM encrypted cookie
//!   and site-storage persistence sealed with a per-bot key derived via
//!   HKDF-SHA256 from the OS keychain master key.
//! - `BotBrowserProfileKind::OpenWeb { run_id }`: signed-out ephemeral in-memory
//!   profile (`private-openweb-<run_id>`) with extensions disabled and zero
//!   persisted cookies or site storage.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::hkdf::{Salt, HKDF_SHA256};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

use crate::outside_cookies::{OutsideCookie, SameSite};
use crate::profile::{ProfileRegistry, BOT_PREFIX, OPEN_WEB_PREFIX};

/// Identifies which isolated browser profile a Bot tab runs in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BotBrowserProfileKind {
    /// Authenticated per-Bot profile for the owner's configured sites.
    /// In-memory CEF profile (`private-bot-<bot_id>`), extensions disabled,
    /// cookies & site storage persisted ONLY in encrypted keychain-sealed vault.
    MySites { bot_id: String },
    /// Ephemeral signed-out profile for open-web reading.
    /// In-memory CEF profile (`private-openweb-<run_id>`), extensions disabled,
    /// zero persisted cookies or site storage.
    OpenWeb { run_id: String },
}

impl BotBrowserProfileKind {
    /// Returns the validated in-memory CEF profile ID (`private-bot-*` or `private-openweb-*`).
    pub fn profile_id(&self) -> Result<String, String> {
        match self {
            Self::MySites { bot_id } => {
                let clean = sanitize_identifier(bot_id, "bot_id")?;
                let id = format!("{BOT_PREFIX}{clean}");
                ProfileRegistry::validate_id(&id)
            }
            Self::OpenWeb { run_id } => {
                let clean = sanitize_identifier(run_id, "run_id")?;
                let id = format!("{OPEN_WEB_PREFIX}{clean}");
                ProfileRegistry::validate_id(&id)
            }
        }
    }

    /// Chrome extensions are strictly disabled for ALL Bot profiles.
    pub fn allows_extensions(&self) -> bool {
        false
    }

    /// Only `MySites` profiles persist encrypted cookies/storage between runs.
    pub fn persists_state(&self) -> bool {
        matches!(self, Self::MySites { .. })
    }
}

fn sanitize_identifier(raw: &str, label: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("{label} cannot be empty."));
    }
    if trimmed.len() > 44
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(format!(
            "{label} must be 1-44 ASCII alphanumeric, `-`, or `_` characters."
        ));
    }
    Ok(trimmed.to_owned())
}

/// Serializable cookie persisted inside a `MySites` Bot profile vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SealedBotCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub expires: Option<i64>,
    pub same_site: String,
}

impl From<&OutsideCookie> for SealedBotCookie {
    fn from(c: &OutsideCookie) -> Self {
        Self {
            name: c.name.clone(),
            value: c.value.clone(),
            domain: c.domain.clone(),
            path: if c.path.starts_with('/') {
                c.path.clone()
            } else {
                "/".to_owned()
            },
            secure: c.secure,
            http_only: c.http_only,
            expires: c.expires,
            same_site: match c.same_site {
                SameSite::Unset => "unset",
                SameSite::None => "none",
                SameSite::Lax => "lax",
                SameSite::Strict => "strict",
            }
            .to_owned(),
        }
    }
}

impl From<SealedBotCookie> for OutsideCookie {
    fn from(c: SealedBotCookie) -> Self {
        Self {
            name: c.name,
            value: c.value,
            domain: c.domain,
            path: c.path,
            secure: c.secure,
            http_only: c.http_only,
            expires: c.expires,
            same_site: match c.same_site.as_str() {
                "none" => SameSite::None,
                "lax" => SameSite::Lax,
                "strict" => SameSite::Strict,
                _ => SameSite::Unset,
            },
        }
    }
}

/// Persisted cookies and per-origin site storage for a single `MySites` Bot profile.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotSiteState {
    pub cookies: Vec<SealedBotCookie>,
    /// Origin (e.g. `https://canvas.university.edu`) -> key/value storage entries.
    pub local_storage: HashMap<String, HashMap<String, String>>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SealedEnvelope {
    version: u32,
    bot_id: String,
    nonce_b64: String,
    ciphertext_b64: String,
}

/// Encrypted on-disk vault for per-Bot `MySites` cookies and site storage.
///
/// Sealed with AES-256-GCM using a per-bot subkey derived via HKDF-SHA256 from
/// the 32-byte OS keychain master key and AAD bound to `bot_id`, so neither
/// another Bot nor raw disk inspection can read a Bot's session state.
pub struct BotProfileVault {
    vault_root: PathBuf,
}

impl BotProfileVault {
    pub fn new(profiles_root: &Path) -> Self {
        Self {
            vault_root: profiles_root.join("bot-vaults"),
        }
    }

    fn vault_file(&self, bot_id: &str) -> Result<PathBuf, String> {
        let clean = sanitize_identifier(bot_id, "bot_id")?;
        Ok(self.vault_root.join(format!("{clean}.sealed.json")))
    }

    /// Encrypts and saves cookies & site storage for a `MySites` profile.
    /// Explicitly refuses persisting anything for `OpenWeb` profiles.
    pub fn save_state(
        &self,
        kind: &BotBrowserProfileKind,
        master_key: &[u8; 32],
        state: &BotSiteState,
    ) -> Result<(), String> {
        let BotBrowserProfileKind::MySites { bot_id } = kind else {
            return Err(
                "OpenWeb profiles are ephemeral and never persist cookies or storage.".to_owned(),
            );
        };
        let clean_bot_id = sanitize_identifier(bot_id, "bot_id")?;
        let path = self.vault_file(&clean_bot_id)?;
        std::fs::create_dir_all(&self.vault_root)
            .map_err(|e| format!("Failed to create bot vault directory: {e}"))?;

        let plaintext = serde_json::to_vec(state)
            .map_err(|e| format!("Failed to serialize bot profile state: {e}"))?;
        let key = derive_bot_key(master_key, &clean_bot_id)?;
        let rng = SystemRandom::new();
        let mut nonce_bytes = [0u8; NONCE_LEN];
        rng.fill(&mut nonce_bytes)
            .map_err(|_| "OS randomness unavailable while sealing bot profile.".to_owned())?;
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);

        let mut in_out = plaintext;
        key.seal_in_place_append_tag(nonce, Aad::from(aad_for(&clean_bot_id)), &mut in_out)
            .map_err(|_| "Failed to seal bot profile state.".to_owned())?;

        let envelope = SealedEnvelope {
            version: 1,
            bot_id: clean_bot_id,
            nonce_b64: base64::engine::general_purpose::STANDARD.encode(nonce_bytes),
            ciphertext_b64: base64::engine::general_purpose::STANDARD.encode(in_out),
        };
        let encoded = serde_json::to_vec_pretty(&envelope)
            .map_err(|e| format!("Failed to encode sealed bot profile: {e}"))?;

        let tmp = path.with_extension(format!("{}.part", uuid::Uuid::new_v4().simple()));
        std::fs::write(&tmp, &encoded)
            .map_err(|e| format!("Failed to write sealed bot profile: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, &path)
            .map_err(|e| format!("Failed to finalize sealed bot profile: {e}"))?;
        Ok(())
    }

    /// Loads and decrypts cookies & site storage for a `MySites` profile.
    /// Always returns an empty state (and reads nothing from disk) for `OpenWeb`.
    pub fn load_state(
        &self,
        kind: &BotBrowserProfileKind,
        master_key: &[u8; 32],
    ) -> Result<BotSiteState, String> {
        let BotBrowserProfileKind::MySites { bot_id } = kind else {
            return Ok(BotSiteState::default());
        };
        let clean_bot_id = sanitize_identifier(bot_id, "bot_id")?;
        let path = self.vault_file(&clean_bot_id)?;
        if !path.is_file() {
            return Ok(BotSiteState::default());
        }

        let raw =
            std::fs::read(&path).map_err(|e| format!("Failed to read sealed bot profile: {e}"))?;
        let envelope: SealedEnvelope = serde_json::from_slice(&raw)
            .map_err(|e| format!("Corrupt sealed bot profile envelope: {e}"))?;
        if envelope.version != 1 || envelope.bot_id != clean_bot_id {
            return Err("Sealed bot profile identity mismatch.".to_owned());
        }

        let nonce_raw = base64::engine::general_purpose::STANDARD
            .decode(&envelope.nonce_b64)
            .map_err(|_| "Invalid sealed bot profile nonce.".to_owned())?;
        let nonce_arr: [u8; NONCE_LEN] = nonce_raw
            .try_into()
            .map_err(|_| "Invalid sealed bot profile nonce length.".to_owned())?;
        let mut ciphertext = base64::engine::general_purpose::STANDARD
            .decode(&envelope.ciphertext_b64)
            .map_err(|_| "Invalid sealed bot profile ciphertext.".to_owned())?;

        let key = derive_bot_key(master_key, &clean_bot_id)?;
        let plaintext = key
            .open_in_place(
                Nonce::assume_unique_for_key(nonce_arr),
                Aad::from(aad_for(&clean_bot_id)),
                &mut ciphertext,
            )
            .map_err(|_| {
                "Failed to authenticate sealed bot profile (wrong key or tampered data).".to_owned()
            })?;

        serde_json::from_slice(plaintext)
            .map_err(|e| format!("Failed to deserialize bot profile state: {e}"))
    }

    /// Permanently wipes a Bot's sealed cookie/site-storage vault.
    pub fn wipe(&self, bot_id: &str) -> Result<(), String> {
        let path = self.vault_file(bot_id)?;
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|e| format!("Failed to remove sealed bot profile: {e}"))?;
        }
        Ok(())
    }
}

fn aad_for(bot_id: &str) -> Vec<u8> {
    format!("misty-bot-profile-v1:{bot_id}").into_bytes()
}

struct Aes256KeyLen;
impl ring::hkdf::KeyType for Aes256KeyLen {
    fn len(&self) -> usize {
        32
    }
}

fn derive_bot_key(master_key: &[u8; 32], bot_id: &str) -> Result<LessSafeKey, String> {
    let salt = Salt::new(HKDF_SHA256, b"misty-bot-browser-vault-v1");
    let prk = salt.extract(master_key);
    let info = [b"bot:".as_slice(), bot_id.as_bytes()];
    let okm = prk
        .expand(&info, Aes256KeyLen)
        .map_err(|_| "HKDF expansion failed.".to_owned())?;
    let mut subkey = [0u8; 32];
    okm.fill(&mut subkey)
        .map_err(|_| "HKDF key material fill failed.".to_owned())?;
    let unbound = UnboundKey::new(&AES_256_GCM, &subkey)
        .map_err(|_| "Failed to initialize AES-256-GCM key.".to_owned())?;
    Ok(LessSafeKey::new(unbound))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bot_profiles_are_in_memory_and_disable_extensions() {
        let my_sites = BotBrowserProfileKind::MySites {
            bot_id: "study_bot".into(),
        };
        let open_web = BotBrowserProfileKind::OpenWeb {
            run_id: "run-42".into(),
        };

        let my_id = my_sites.profile_id().unwrap();
        let ow_id = open_web.profile_id().unwrap();
        assert_eq!(my_id, "private-bot-study_bot");
        assert_eq!(ow_id, "private-openweb-run-42");
        assert!(crate::profile::in_memory(&my_id));
        assert!(crate::profile::in_memory(&ow_id));
        assert!(!my_sites.allows_extensions());
        assert!(!open_web.allows_extensions());
        assert!(my_sites.persists_state());
        assert!(!open_web.persists_state());

        let bad = BotBrowserProfileKind::MySites {
            bot_id: "../escape".into(),
        };
        assert!(bad.profile_id().is_err());
    }

    #[test]
    fn vault_seals_per_bot_and_refuses_open_web_persistence() {
        let tmp = tempfile::tempdir().unwrap();
        let vault = BotProfileVault::new(tmp.path());
        let key_a = [0x42u8; 32];
        let key_wrong = [0x99u8; 32];

        let bot_a = BotBrowserProfileKind::MySites {
            bot_id: "bot_alpha".into(),
        };
        let bot_b = BotBrowserProfileKind::MySites {
            bot_id: "bot_beta".into(),
        };
        let open_web = BotBrowserProfileKind::OpenWeb {
            run_id: "run_1".into(),
        };

        let mut storage = HashMap::new();
        storage.insert(
            "https://portal.example.edu".to_owned(),
            HashMap::from([("theme".to_owned(), "dark".to_owned())]),
        );
        let state = BotSiteState {
            cookies: vec![SealedBotCookie {
                name: "session".into(),
                value: "secret-session-cookie-value".into(),
                domain: ".portal.example.edu".into(),
                path: "/".into(),
                secure: true,
                http_only: true,
                expires: Some(1_900_000_000),
                same_site: "lax".into(),
            }],
            local_storage: storage,
        };

        // OpenWeb must NEVER persist cookies.
        assert!(vault.save_state(&open_web, &key_a, &state).is_err());
        assert_eq!(
            vault.load_state(&open_web, &key_a).unwrap(),
            BotSiteState::default()
        );

        // Save MySites state encrypted on disk.
        vault.save_state(&bot_a, &key_a, &state).unwrap();
        let raw_on_disk =
            std::fs::read_to_string(tmp.path().join("bot-vaults/bot_alpha.sealed.json")).unwrap();
        assert!(!raw_on_disk.contains("secret-session-cookie-value"));

        // Decrypt with right key & bot succeeds.
        let loaded = vault.load_state(&bot_a, &key_a).unwrap();
        assert_eq!(loaded, state);

        // Wrong master key fails authentication.
        assert!(vault.load_state(&bot_a, &key_wrong).is_err());

        // Cross-bot isolation: bot_b has empty vault, and copying bot_a's blob to bot_b fails auth.
        assert_eq!(
            vault.load_state(&bot_b, &key_a).unwrap(),
            BotSiteState::default()
        );
        std::fs::copy(
            tmp.path().join("bot-vaults/bot_alpha.sealed.json"),
            tmp.path().join("bot-vaults/bot_beta.sealed.json"),
        )
        .unwrap();
        assert!(vault.load_state(&bot_b, &key_a).is_err());

        vault.wipe("bot_alpha").unwrap();
        assert_eq!(
            vault.load_state(&bot_a, &key_a).unwrap(),
            BotSiteState::default()
        );
    }
}
