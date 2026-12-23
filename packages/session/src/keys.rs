//! The key that proves a request comes from this phone: one for each server, made here and never
//! leaving the Secure Enclave. The simulator has no enclave, so there it stays in the keychain.

use crate::Problem;
use session::{KeyError, PublicKey, Request};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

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
            return Err(format!("This phone's sign-in key couldn't be read ({status})"));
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
mod enclave {
    const NONE: &str = "There is nowhere safe to keep a key here";
    pub struct Signer;
    pub fn kept(_: &str) -> Result<Option<Signer>, String> {
        Err(NONE.into())
    }
    pub fn create(_: &str) -> Result<Signer, String> {
        Err(NONE.into())
    }
    pub fn forget(_: &str) {}
    impl Signer {
        pub fn public_point(&self) -> Result<Vec<u8>, String> {
            Err(NONE.into())
        }
        pub fn sign(&self, _: &[u8]) -> Result<Vec<u8>, String> {
            Err(NONE.into())
        }
    }
}

struct Key {
    signer: enclave::Signer,
    public: PublicKey,
}

impl Key {
    fn of(signer: enclave::Signer) -> Result<Self, String> {
        let public = PublicKey::from_sec1(&signer.public_point()?).map_err(|error| error.to_string())?;
        Ok(Self { signer, public })
    }
}

static KEYS: OnceLock<Mutex<HashMap<String, Arc<Key>>>> = OnceLock::new();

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
    let request = Request { method, url, access_token: token, nonce, issued_at: now() };
    key.public
        .proof(&request, |signed| {
            let signature = key.signer.sign(signed).map_err(|_| KeyError::Damaged)?;
            session::raw_signature(&signature)
        })
        .map_err(|_| Problem::Locked)
}
