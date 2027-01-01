//! Short secrets in the phone's keychain. They stay on this phone, out of backups, and can be read
//! while it is locked once it has been unlocked since it was turned on.

#[cfg(all(target_vendor = "apple", not(test)))]
mod apple {
    use objc2_core_foundation::{
        kCFBooleanTrue, CFData, CFDictionary, CFRetained, CFString, CFType,
    };
    use objc2_security::{
        errSecItemNotFound, errSecSuccess, kSecAttrAccessible,
        kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly, kSecAttrAccount, kSecAttrService,
        kSecClass, kSecClassGenericPassword, kSecMatchLimit, kSecMatchLimitOne, kSecReturnData,
        kSecValueData, SecItemAdd, SecItemCopyMatching, SecItemDelete, SecItemUpdate,
    };
    use std::ptr::NonNull;

    const SERVICE: &str = "com.mistysys.mobile";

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

    pub fn read(name: &str) -> Result<Option<String>, String> {
        let (service, account) = (CFString::from_str(SERVICE), CFString::from_str(name));
        let yes = unsafe { kCFBooleanTrue }.ok_or("The keychain is unavailable")?;
        let query = unsafe {
            dictionary(&[
                (kSecClass, ty(kSecClassGenericPassword)),
                (kSecAttrService, ty(&*service)),
                (kSecAttrAccount, ty(&*account)),
                (kSecReturnData, ty(yes)),
                (kSecMatchLimit, ty(kSecMatchLimitOne)),
            ])
        };
        let mut found: *const CFType = std::ptr::null();
        let status = unsafe { SecItemCopyMatching(untyped(&query), &mut found) };
        if status == errSecItemNotFound {
            return Ok(None);
        }
        if status != errSecSuccess {
            return Err(format!("The keychain couldn't be read ({status})"));
        }
        let found = NonNull::new(found.cast_mut()).ok_or("The keychain returned nothing")?;
        let data = unsafe { CFRetained::from_raw(found) }
            .downcast::<CFData>()
            .map_err(|_| "The keychain returned something else".to_owned())?;
        String::from_utf8(data.to_vec())
            .map(Some)
            .map_err(|_| "The keychain returned something else".to_owned())
    }

    pub fn write(name: &str, value: &str) -> Result<(), String> {
        let (service, account) = (CFString::from_str(SERVICE), CFString::from_str(name));
        let data = CFData::from_bytes(value.as_bytes());
        let named = unsafe {
            [
                (kSecClass, ty(kSecClassGenericPassword)),
                (kSecAttrService, ty(&*service)),
                (kSecAttrAccount, ty(&*account)),
            ]
        };
        let held = unsafe {
            [
                (kSecValueData, ty(&*data)),
                (
                    kSecAttrAccessible,
                    ty(kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly),
                ),
            ]
        };
        let (query, changes) = (dictionary(&named), dictionary(&held));
        let mut status = unsafe { SecItemUpdate(untyped(&query), untyped(&changes)) };
        if status == errSecItemNotFound {
            let item = dictionary(&[&named[..], &held[..]].concat());
            status = unsafe { SecItemAdd(untyped(&item), std::ptr::null_mut()) };
        }
        if status == errSecSuccess {
            Ok(())
        } else {
            Err(format!("The keychain couldn't be written ({status})"))
        }
    }

    pub fn delete(name: &str) -> Result<(), String> {
        let (service, account) = (CFString::from_str(SERVICE), CFString::from_str(name));
        let query = unsafe {
            dictionary(&[
                (kSecClass, ty(kSecClassGenericPassword)),
                (kSecAttrService, ty(&*service)),
                (kSecAttrAccount, ty(&*account)),
            ])
        };
        let status = unsafe { SecItemDelete(untyped(&query)) };
        if status == errSecSuccess || status == errSecItemNotFound {
            Ok(())
        } else {
            Err(format!("The keychain couldn't be written ({status})"))
        }
    }
}

#[cfg(all(target_vendor = "apple", not(test)))]
pub use apple::{delete, read, write};

/// Encrypted app-private file-backed secret store used on Android and non-Apple targets.
#[cfg(all(not(target_vendor = "apple"), not(test)))]
mod sealed_file {
    use crate::keys::portable_enclave::{sealing_key_in, storage_dir};
    use aes_gcm::{
        aead::{Aead, Payload},
        Aes256Gcm, KeyInit, Nonce,
    };
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use sha2::{Digest, Sha256};
    use std::{fs, path::PathBuf};
    use zeroize::Zeroizing;

    const NONCE_LEN: usize = 12;
    const AAD_PREFIX: &[u8] = b"misty-session-secret-v1\0";

    fn secret_path(name: &str) -> Result<(PathBuf, PathBuf), String> {
        let dir = storage_dir()?;
        let digest = URL_SAFE_NO_PAD.encode(Sha256::digest(name.as_bytes()));
        let path = dir.join(format!("sec-{digest}.enc"));
        Ok((dir, path))
    }

    fn aad(name: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(AAD_PREFIX.len() + name.len());
        out.extend_from_slice(AAD_PREFIX);
        out.extend_from_slice(name.as_bytes());
        out
    }

    pub fn read(name: &str) -> Result<Option<String>, String> {
        let (dir, path) = secret_path(name)?;
        if !path.exists() {
            return Ok(None);
        }
        let sealed =
            fs::read(&path).map_err(|error| format!("Secret store couldn't be read: {error}"))?;
        if sealed.len() <= NONCE_LEN {
            return Err("Stored secret is damaged".to_owned());
        }
        let key = sealing_key_in(&dir)?;
        let cipher = Aes256Gcm::new_from_slice(key.as_ref())
            .map_err(|_| "Could not initialize secret cipher".to_owned())?;
        let nonce_arr: [u8; NONCE_LEN] = sealed[..NONCE_LEN]
            .try_into()
            .map_err(|_| "Stored secret is damaged".to_owned())?;
        let plain = Zeroizing::new(
            cipher
                .decrypt(
                    &Nonce::from(nonce_arr),
                    Payload {
                        msg: &sealed[NONCE_LEN..],
                        aad: &aad(name),
                    },
                )
                .map_err(|_| "Stored secret couldn't be decrypted".to_owned())?,
        );
        String::from_utf8(plain.to_vec())
            .map(Some)
            .map_err(|_| "Stored secret is not valid UTF-8".to_owned())
    }

    pub fn write(name: &str, value: &str) -> Result<(), String> {
        let (dir, path) = secret_path(name)?;
        let key = sealing_key_in(&dir)?;
        let cipher = Aes256Gcm::new_from_slice(key.as_ref())
            .map_err(|_| "Could not initialize secret cipher".to_owned())?;
        let mut nonce_bytes = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce_bytes)
            .map_err(|error| format!("Could not generate secret nonce: {error}"))?;
        let ciphertext = cipher
            .encrypt(
                &Nonce::from(nonce_bytes),
                Payload {
                    msg: value.as_bytes(),
                    aad: &aad(name),
                },
            )
            .map_err(|_| "Could not encrypt secret".to_owned())?;
        let mut sealed = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        sealed.extend_from_slice(&nonce_bytes);
        sealed.extend_from_slice(&ciphertext);
        let temp = path.with_extension("tmp");
        fs::write(&temp, &sealed)
            .map_err(|error| format!("Secret store couldn't be written: {error}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&temp, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&temp, &path)
            .map_err(|error| format!("Secret store couldn't be updated: {error}"))?;
        Ok(())
    }

    pub fn delete(name: &str) -> Result<(), String> {
        let (_, path) = secret_path(name)?;
        if path.exists() {
            fs::remove_file(&path)
                .map_err(|error| format!("Secret store couldn't delete item: {error}"))?;
        }
        Ok(())
    }
}

#[cfg(all(not(target_vendor = "apple"), not(test)))]
pub use sealed_file::{delete, read, write};

/// Tests keep secrets in memory, so they never touch the keychain of the computer they run on.
#[cfg(test)]
mod memory {
    use std::{
        collections::HashMap,
        sync::{Mutex, OnceLock},
    };

    static HELD: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

    fn held() -> std::sync::MutexGuard<'static, HashMap<String, String>> {
        HELD.get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|held| held.into_inner())
    }

    pub fn read(name: &str) -> Result<Option<String>, String> {
        Ok(held().get(name).cloned())
    }

    pub fn write(name: &str, value: &str) -> Result<(), String> {
        held().insert(name.to_owned(), value.to_owned());
        Ok(())
    }

    pub fn delete(name: &str) -> Result<(), String> {
        held().remove(name);
        Ok(())
    }
}

#[cfg(test)]
pub use memory::{delete, read, write};
