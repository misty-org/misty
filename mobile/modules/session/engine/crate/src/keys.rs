//! The key that proves a request comes from this phone: one for each server, made here and never
//! leaving the Secure Enclave on Apple devices, or an AES-256-GCM sealed P-256 key store inside
//! the OS-protected app-private directory on Android and other non-Apple targets.

use crate::Problem;
use misty_core::auth::{HostRequest, KeyError, PublicKey, Request};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

/// Encrypted file-backed P-256 key backend used on Android and non-Apple targets,
/// and exercised directly by unit tests on every platform.
#[cfg_attr(target_vendor = "apple", allow(dead_code))]
pub(crate) mod portable_enclave {
    use aes_gcm::{
        aead::{Aead, Payload},
        Aes256Gcm, KeyInit, Nonce,
    };
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use p256::ecdsa::{signature::Signer as EcdsaSigner, Signature, SigningKey};
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::Mutex,
    };
    use zeroize::Zeroizing;

    const NONCE_LEN: usize = 12;
    const KEY_LEN: usize = 32;
    const AAD_PREFIX: &[u8] = b"misty-session-p256-v1\0";

    static STORAGE_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
    static MASTER_KEY: Mutex<Option<Zeroizing<[u8; KEY_LEN]>>> = Mutex::new(None);

    pub struct Signer {
        signing: SigningKey,
    }

    impl Signer {
        pub fn public_point(&self) -> Result<Vec<u8>, String> {
            Ok(self
                .signing
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes()
                .to_vec())
        }

        pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>, String> {
            let signature: Signature = self.signing.sign(message);
            Ok(signature.to_der().as_bytes().to_vec())
        }
    }

    pub fn set_storage_dir(path: PathBuf) {
        if let Ok(mut held) = STORAGE_DIR.lock() {
            *held = Some(path);
        }
    }

    pub fn set_master_key(key: [u8; KEY_LEN]) {
        if let Ok(mut held) = MASTER_KEY.lock() {
            *held = Some(Zeroizing::new(key));
        }
    }

    pub fn storage_dir() -> Result<PathBuf, String> {
        if let Ok(held) = STORAGE_DIR.lock() {
            if let Some(dir) = held.as_ref() {
                return Ok(dir.clone());
            }
        }
        if let Ok(dir) = std::env::var("MISTY_SESSION_KEY_DIR") {
            let trimmed = dir.trim();
            if !trimmed.is_empty() {
                return Ok(PathBuf::from(trimmed));
            }
        }
        if cfg!(test) {
            return Ok(
                std::env::temp_dir().join(format!("misty-session-test-{}", std::process::id()))
            );
        }
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.trim().is_empty() {
                return Ok(PathBuf::from(xdg).join("misty-mobile").join("keys"));
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return Ok(PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("misty-mobile")
                    .join("keys"));
            }
        }
        Err("Unable to resolve an app-private key directory".to_owned())
    }

    fn ensure_private_dir(dir: &Path) -> Result<(), String> {
        fs::create_dir_all(dir)
            .map_err(|error| format!("Could not create private key directory: {error}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
        Ok(())
    }

    fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            ensure_private_dir(parent)?;
        }
        let temp = path.with_extension("tmp");
        fs::write(&temp, bytes)
            .map_err(|error| format!("Could not write protected key file: {error}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&temp, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&temp, path)
            .map_err(|error| format!("Could not finalize protected key file: {error}"))?;
        Ok(())
    }

    pub fn sealing_key_in(dir: &Path) -> Result<Zeroizing<[u8; KEY_LEN]>, String> {
        if let Ok(held) = MASTER_KEY.lock() {
            if let Some(key) = held.as_ref() {
                return Ok(Zeroizing::new(**key));
            }
        }
        // The system's own key store holds it there. A key beside what it seals would protect nothing.
        if cfg!(target_os = "android") {
            return Err("This phone's key store gave no key".to_owned());
        }
        ensure_private_dir(dir)?;
        let master_path = dir.join("master.key");
        if master_path.exists() {
            let raw = Zeroizing::new(
                fs::read(&master_path)
                    .map_err(|error| format!("Could not read master key: {error}"))?,
            );
            if raw.len() != KEY_LEN {
                return Err("Master key is damaged".to_owned());
            }
            let mut key = Zeroizing::new([0u8; KEY_LEN]);
            key.copy_from_slice(&raw);
            return Ok(key);
        }
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        getrandom::fill(key.as_mut())
            .map_err(|error| format!("Could not generate master key: {error}"))?;
        write_private_file(&master_path, key.as_ref())?;
        Ok(key)
    }

    fn origin_file(dir: &Path, origin: &str) -> PathBuf {
        let digest = URL_SAFE_NO_PAD.encode(Sha256::digest(origin.as_bytes()));
        dir.join(format!("p256-{digest}.enc"))
    }

    fn aad(origin: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(AAD_PREFIX.len() + origin.len());
        out.extend_from_slice(AAD_PREFIX);
        out.extend_from_slice(origin.as_bytes());
        out
    }

    pub fn kept_in(dir: &Path, origin: &str) -> Result<Option<Signer>, String> {
        let path = origin_file(dir, origin);
        if !path.exists() {
            return Ok(None);
        }
        let sealed = fs::read(&path)
            .map_err(|error| format!("This device's sign-in key couldn't be read: {error}"))?;
        if sealed.len() <= NONCE_LEN {
            return Err("This device's sign-in key is damaged".to_owned());
        }
        let key = sealing_key_in(dir)?;
        let cipher = Aes256Gcm::new_from_slice(key.as_ref())
            .map_err(|_| "Could not initialize key cipher".to_owned())?;
        let nonce_arr: [u8; NONCE_LEN] = sealed[..NONCE_LEN]
            .try_into()
            .map_err(|_| "This device's sign-in key is damaged".to_owned())?;
        let nonce = Nonce::from(nonce_arr);
        let plain = Zeroizing::new(
            cipher
                .decrypt(
                    &nonce,
                    Payload {
                        msg: &sealed[NONCE_LEN..],
                        aad: &aad(origin),
                    },
                )
                .map_err(|_| "This device's sign-in key couldn't be decrypted".to_owned())?,
        );
        let signing = SigningKey::from_slice(plain.as_ref())
            .map_err(|_| "This device's sign-in key is damaged".to_owned())?;
        Ok(Some(Signer { signing }))
    }

    pub fn create_in(dir: &Path, origin: &str) -> Result<Signer, String> {
        ensure_private_dir(dir)?;
        let mut scalar = Zeroizing::new([0u8; KEY_LEN]);
        let signing = {
            let mut created = None;
            for _ in 0..8 {
                getrandom::fill(scalar.as_mut())
                    .map_err(|error| format!("Could not generate sign-in key: {error}"))?;
                if let Ok(candidate) = SigningKey::from_slice(scalar.as_ref()) {
                    created = Some(candidate);
                    break;
                }
            }
            created.ok_or_else(|| "Could not generate a valid P-256 key".to_owned())?
        };
        let key = sealing_key_in(dir)?;
        let cipher = Aes256Gcm::new_from_slice(key.as_ref())
            .map_err(|_| "Could not initialize key cipher".to_owned())?;
        let mut nonce_bytes = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce_bytes)
            .map_err(|error| format!("Could not generate nonce: {error}"))?;
        let raw_secret = Zeroizing::new(signing.to_bytes());
        let ciphertext = cipher
            .encrypt(
                &Nonce::from(nonce_bytes),
                Payload {
                    msg: raw_secret.as_ref(),
                    aad: &aad(origin),
                },
            )
            .map_err(|_| "Could not seal sign-in key".to_owned())?;
        let mut sealed = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        sealed.extend_from_slice(&nonce_bytes);
        sealed.extend_from_slice(&ciphertext);
        write_private_file(&origin_file(dir, origin), &sealed)?;
        Ok(Signer { signing })
    }

    pub fn forget_in(dir: &Path, origin: &str) {
        let path = origin_file(dir, origin);
        if path.exists() {
            let _ = fs::remove_file(path);
        }
    }

    pub fn kept(origin: &str) -> Result<Option<Signer>, String> {
        kept_in(&storage_dir()?, origin)
    }

    pub fn create(origin: &str) -> Result<Signer, String> {
        create_in(&storage_dir()?, origin)
    }

    pub fn forget(origin: &str) {
        if let Ok(dir) = storage_dir() {
            forget_in(&dir, origin);
        }
    }
}

#[cfg(target_vendor = "apple")]
mod enclave {
    use objc2_core_foundation::{
        CFBoolean, CFData, CFDictionary, CFError, CFNumber, CFRetained, CFString, CFType,
    };
    use objc2_security::{
        errSecItemNotFound, errSecSuccess, kSecAttrAccessControl,
        kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly, kSecAttrApplicationTag,
        kSecAttrIsPermanent, kSecAttrKeyClass, kSecAttrKeyClassPrivate, kSecAttrKeySizeInBits,
        kSecAttrKeyType, kSecAttrKeyTypeECSECPrimeRandom, kSecAttrTokenID,
        kSecAttrTokenIDSecureEnclave, kSecClass, kSecClassKey,
        kSecKeyAlgorithmECDSASignatureMessageX962SHA256, kSecMatchLimit, kSecMatchLimitOne,
        kSecPrivateKeyAttrs, kSecReturnRef, SecAccessControl, SecAccessControlCreateFlags,
        SecItemCopyMatching, SecItemDelete, SecKey,
    };
    use std::ptr::NonNull;

    const TAG: &str = "com.mistysys.mobile";
    /// Only a real phone has a Secure Enclave to make the key in.
    const ENCLAVE: bool = cfg!(all(target_os = "ios", not(target_abi = "sim")));
    /// A test's key is never written to the keychain of the computer it runs on.
    const KEPT: bool = !cfg!(test);

    pub struct Signer(CFRetained<SecKey>);

    // Security framework keys may be used from any thread.
    unsafe impl Send for Signer {}
    unsafe impl Sync for Signer {}

    fn ty<T: AsRef<CFType> + ?Sized>(value: &T) -> &CFType {
        value.as_ref()
    }

    fn dictionary(pairs: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFString, CFType>> {
        let keys: Vec<&CFString> = pairs.iter().map(|(key, _)| *key).collect();
        let values: Vec<&CFType> = pairs.iter().map(|(_, value)| *value).collect();
        CFDictionary::from_slices(&keys, &values)
    }

    fn untyped(dictionary: &CFDictionary<CFString, CFType>) -> &CFDictionary {
        dictionary.as_ref()
    }

    fn tag(origin: &str) -> CFRetained<CFData> {
        CFData::from_bytes(format!("{TAG}\n{origin}").as_bytes())
    }

    fn failure(error: *mut CFError, what: &str) -> String {
        match NonNull::new(error) {
            Some(error) => format!("{what} ({})", unsafe { CFRetained::from_raw(error) }.code()),
            None => what.to_owned(),
        }
    }

    pub fn kept(origin: &str) -> Result<Option<Signer>, String> {
        if !KEPT {
            return Ok(None);
        }
        let tag = tag(origin);
        let yes = CFBoolean::new(true);
        let mut pairs: Vec<(&CFString, &CFType)> = unsafe {
            vec![
                (kSecClass, ty(kSecClassKey)),
                (kSecAttrApplicationTag, ty(&*tag)),
                (kSecAttrKeyClass, ty(kSecAttrKeyClassPrivate)),
                (kSecReturnRef, ty(yes)),
                (kSecMatchLimit, ty(kSecMatchLimitOne)),
            ]
        };
        if ENCLAVE {
            pairs.push(unsafe { (kSecAttrTokenID, ty(kSecAttrTokenIDSecureEnclave)) });
        }
        let query = dictionary(&pairs);
        let mut found: *const CFType = std::ptr::null();
        let status = unsafe { SecItemCopyMatching(untyped(&query), &mut found) };
        if status == errSecItemNotFound {
            return Ok(None);
        }
        if status != errSecSuccess {
            return Err(format!(
                "This phone's sign-in key couldn't be read ({status})"
            ));
        }
        let found = NonNull::new(found.cast_mut()).ok_or("The keychain returned no key")?;
        unsafe { CFRetained::from_raw(found) }
            .downcast::<SecKey>()
            .map(|key| Some(Signer(key)))
            .map_err(|_| "The keychain returned something other than a key".to_owned())
    }

    pub fn create(origin: &str) -> Result<Signer, String> {
        const FAILED: &str = "This phone couldn't make a sign-in key";
        let tag = tag(origin);
        let mut error: *mut CFError = std::ptr::null_mut();
        let access = unsafe {
            SecAccessControl::with_flags(
                None,
                ty(kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly),
                if ENCLAVE {
                    SecAccessControlCreateFlags::PrivateKeyUsage
                } else {
                    SecAccessControlCreateFlags::empty()
                },
                &mut error,
            )
        }
        .ok_or_else(|| failure(error, FAILED))?;
        let permanent = CFBoolean::new(KEPT);
        let mut private: Vec<(&CFString, &CFType)> =
            unsafe { vec![(kSecAttrIsPermanent, ty(permanent))] };
        if KEPT {
            private.extend(unsafe {
                [
                    (kSecAttrApplicationTag, ty(&*tag)),
                    (kSecAttrAccessControl, ty(&*access)),
                ]
            });
        }
        let private = dictionary(&private);
        let bits = CFNumber::new_i32(256);
        let mut pairs: Vec<(&CFString, &CFType)> = unsafe {
            vec![
                (kSecAttrKeyType, ty(kSecAttrKeyTypeECSECPrimeRandom)),
                (kSecAttrKeySizeInBits, ty(&*bits)),
                (kSecPrivateKeyAttrs, ty(untyped(&private))),
            ]
        };
        if ENCLAVE {
            pairs.push(unsafe { (kSecAttrTokenID, ty(kSecAttrTokenIDSecureEnclave)) });
        }
        let mut error: *mut CFError = std::ptr::null_mut();
        unsafe { SecKey::new_random_key(untyped(&dictionary(&pairs)), &mut error) }
            .map(Signer)
            .ok_or_else(|| failure(error, FAILED))
    }

    pub fn forget(origin: &str) {
        if !KEPT {
            return;
        }
        let tag = tag(origin);
        let query = unsafe {
            dictionary(&[
                (kSecClass, ty(kSecClassKey)),
                (kSecAttrApplicationTag, ty(&*tag)),
            ])
        };
        unsafe { SecItemDelete(untyped(&query)) };
    }

    impl Signer {
        pub fn public_point(&self) -> Result<Vec<u8>, String> {
            const FAILED: &str = "This phone's sign-in key couldn't be read";
            let public = unsafe { self.0.public_key() }.ok_or(FAILED)?;
            let mut error: *mut CFError = std::ptr::null_mut();
            unsafe { public.external_representation(&mut error) }
                .map(|point| point.to_vec())
                .ok_or_else(|| failure(error, FAILED))
        }

        pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>, String> {
            let mut error: *mut CFError = std::ptr::null_mut();
            unsafe {
                self.0.signature(
                    kSecKeyAlgorithmECDSASignatureMessageX962SHA256,
                    &CFData::from_bytes(message),
                    &mut error,
                )
            }
            .map(|signature| signature.to_vec())
            .ok_or_else(|| failure(error, "This phone couldn't sign the request"))
        }
    }
}

#[cfg(not(target_vendor = "apple"))]
use portable_enclave as enclave;

struct Key {
    signer: enclave::Signer,
    public: PublicKey,
}

impl Key {
    fn of(signer: enclave::Signer) -> Result<Self, String> {
        let public =
            PublicKey::from_sec1(&signer.public_point()?).map_err(|error| error.to_string())?;
        Ok(Self { signer, public })
    }
}

static KEYS: OnceLock<Mutex<HashMap<String, Arc<Key>>>> = OnceLock::new();

pub fn set_storage_dir(path: PathBuf) {
    portable_enclave::set_storage_dir(path);
}

pub fn set_master_key(key: [u8; 32]) {
    portable_enclave::set_master_key(key);
}

fn key(origin: &str) -> Result<Arc<Key>, String> {
    let mut held = KEYS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|held| held.into_inner());
    if let Some(key) = held.get(origin) {
        return Ok(key.clone());
    }
    // A key that can't be read, as before the first unlock, is an error and is never replaced.
    let kept = enclave::kept(origin)?.and_then(|signer| Key::of(signer).ok());
    let key = Arc::new(match kept {
        Some(key) => key,
        None => {
            enclave::forget(origin);
            Key::of(enclave::create(origin)?)?
        }
    });
    held.insert(origin.to_owned(), key.clone());
    Ok(key)
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Returns this phone's public JWK and RFC 7638 thumbprint for `origin`.
pub fn public_identity(origin: &str) -> Result<(serde_json::Value, String), Problem> {
    let key = key(origin).map_err(|error| {
        eprintln!("misty: {error}");
        Problem::Locked
    })?;
    Ok((key.public.jwk().clone(), key.public.thumbprint().to_owned()))
}

/// Proves that this phone makes this request, with this token if it has one.
pub fn proof(
    origin: &str,
    method: &str,
    url: &str,
    token: Option<&str>,
    nonce: Option<&str>,
) -> Result<String, Problem> {
    let key = key(origin).map_err(|error| {
        eprintln!("misty: {error}");
        Problem::Locked
    })?;
    let request = Request {
        method,
        url,
        access_token: token,
        nonce,
        issued_at: now(),
    };
    key.public
        .proof(&request, |signed| {
            let signature = key.signer.sign(signed).map_err(|_| KeyError::Damaged)?;
            misty_core::auth::raw_signature(&signature)
        })
        .map_err(|_| Problem::Locked)
}

/// Signs a `misty-host+jwt` proof for calling a remote computer on the owner's account.
pub fn host_proof(
    origin: &str,
    request_id: &str,
    target_device_id: &str,
    op: &str,
    args: &[u8],
) -> Result<String, Problem> {
    let key = key(origin).map_err(|error| {
        eprintln!("misty: {error}");
        Problem::Locked
    })?;
    let request = HostRequest {
        request_id,
        target_device_id,
        op,
        args,
        issued_at: now(),
    };
    key.public
        .host_proof(&request, |signed| {
            let signature = key.signer.sign(signed).map_err(|_| KeyError::Damaged)?;
            misty_core::auth::raw_signature(&signature)
        })
        .map_err(|_| Problem::Locked)
}

/// Signs a long-lived `misty-record+jwt` record matching desktop `crates/session/signed_record.rs`
/// and server `internal/platform/security/signed_record.go`.
pub fn sign_record(
    origin: &str,
    domain: &str,
    payload: &[u8],
    version: i64,
) -> Result<(String, String, u64), Problem> {
    let key = key(origin).map_err(|error| {
        eprintln!("misty: {error}");
        Problem::Locked
    })?;
    let issued_at = now();
    let signature = key
        .public
        .sign_record_with(domain, payload, version, issued_at, |signed| {
            let der = key.signer.sign(signed).map_err(|_| KeyError::Damaged)?;
            misty_core::auth::raw_signature(&der)
        })
        .map_err(|_| Problem::Locked)?;
    Ok((signature, key.public.thumbprint().to_owned(), issued_at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use misty_core::auth::{verify_host_proof, verify_signed_record, DOMAIN_BOT_CARD};
    use std::fs;

    #[test]
    fn portable_enclave_persists_encrypts_and_verifies_signatures() {
        let dir = std::env::temp_dir().join(format!(
            "misty-portable-enclave-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let origin = "https://api.misty.test";
        assert!(portable_enclave::kept_in(&dir, origin).unwrap().is_none());

        let created = portable_enclave::create_in(&dir, origin).unwrap();
        let pub_one = PublicKey::from_sec1(&created.public_point().unwrap()).unwrap();
        let reloaded = portable_enclave::kept_in(&dir, origin)
            .unwrap()
            .expect("key should reload from sealed disk file");
        let pub_two = PublicKey::from_sec1(&reloaded.public_point().unwrap()).unwrap();
        assert_eq!(pub_one.thumbprint(), pub_two.thumbprint());

        let payload = br#"{"job":"Watch calendar","permission_mode":"ask"}"#;
        let issued_at = now();
        let token = pub_two
            .sign_record_with(DOMAIN_BOT_CARD, payload, 2, issued_at, |signed| {
                let der = reloaded.sign(signed).map_err(|_| KeyError::Damaged)?;
                misty_core::auth::raw_signature(&der)
            })
            .unwrap();
        let verified =
            verify_signed_record(&token, DOMAIN_BOT_CARD, payload, pub_one.thumbprint()).unwrap();
        assert_eq!(verified.version, 2);
        assert_eq!(verified.jkt, pub_one.thumbprint());

        // Copying the ciphertext under another origin must fail AAD verification.
        assert!(portable_enclave::kept_in(&dir, "https://other.misty.test")
            .unwrap()
            .is_none());

        portable_enclave::forget_in(&dir, origin);
        assert!(portable_enclave::kept_in(&dir, origin).unwrap().is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn host_proof_and_signed_record_verify_against_session_crate() {
        let origin = "https://verify.misty.test";
        let (_, jkt) = public_identity(origin).unwrap();
        let args = br#"{"verbose":true}"#;
        let hp = host_proof(
            origin,
            "req_0123456789abcdef",
            "dev_target",
            "status.get",
            args,
        )
        .unwrap();
        let checked_host = verify_host_proof(
            &hp,
            &HostRequest {
                request_id: "req_0123456789abcdef",
                target_device_id: "dev_target",
                op: "status.get",
                args,
                issued_at: now(),
            },
            &jkt,
            now(),
        )
        .unwrap();
        assert_eq!(checked_host.jkt, jkt);

        let payload = br#"{"question_id":"bask_1","decision":"allowed_once"}"#;
        let (sig, signer_jkt, _) =
            sign_record(origin, misty_core::auth::DOMAIN_APPROVAL_ANSWER, payload, 1).unwrap();
        assert_eq!(signer_jkt, jkt);
        let checked_record =
            verify_signed_record(&sig, misty_core::auth::DOMAIN_APPROVAL_ANSWER, payload, &jkt).unwrap();
        assert_eq!(checked_record.domain, misty_core::auth::DOMAIN_APPROVAL_ANSWER);
        assert_eq!(checked_record.version, 1);
    }
}
