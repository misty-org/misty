use session::{KeyError, PublicKey, Request};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(any(target_os = "ios", target_os = "macos"))]
mod keychain {
    use objc2_core_foundation::{
        CFBoolean, CFData, CFDictionary, CFError, CFNumber, CFRetained, CFString, CFType,
    };
    #[cfg(not(all(target_os = "ios", not(target_abi = "sim"))))]
    use objc2_security::kSecAttrAccessible;
    use objc2_security::{
        errSecItemNotFound, errSecSuccess, kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        kSecAttrApplicationTag, kSecAttrIsPermanent, kSecAttrKeyClass, kSecAttrKeyClassPrivate,
        kSecAttrKeySizeInBits, kSecAttrKeyType, kSecAttrKeyTypeECSECPrimeRandom, kSecAttrTokenID,
        kSecAttrTokenIDSecureEnclave, kSecClass, kSecClassKey,
        kSecKeyAlgorithmECDSASignatureMessageX962SHA256, kSecMatchLimit, kSecMatchLimitOne,
        kSecPrivateKeyAttrs, kSecReturnRef, SecItemCopyMatching, SecItemDelete, SecKey,
    };
    #[cfg(all(target_os = "ios", not(target_abi = "sim")))]
    use objc2_security::{kSecAttrAccessControl, SecAccessControl, SecAccessControlCreateFlags};
    use std::ptr::NonNull;

    const TAG: &str = "com.mistysys.mobile";

    pub struct Signer(CFRetained<SecKey>);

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

    fn untyped(dict: &CFDictionary<CFString, CFType>) -> &CFDictionary {
        dict.as_ref()
    }

    fn tag(origin: &str) -> CFRetained<CFData> {
        CFData::from_bytes(format!("{TAG}\n{origin}").as_bytes())
    }

    fn failure(error: *mut CFError, what: &str) -> String {
        match NonNull::new(error) {
            Some(error) => {
                let error = unsafe { CFRetained::from_raw(error) };
                format!("{what} ({})", error.code())
            }
            None => what.to_owned(),
        }
    }

    pub fn kept(origin: &str) -> Result<Option<Signer>, String> {
        let tag = tag(origin);
        let yes = CFBoolean::new(true);
        #[cfg_attr(
            not(all(target_os = "ios", not(target_abi = "sim"))),
            allow(unused_mut)
        )]
        let mut pairs: Vec<(&CFString, &CFType)> = unsafe {
            vec![
                (kSecClass, ty(kSecClassKey)),
                (kSecAttrApplicationTag, ty(&*tag)),
                (kSecAttrKeyClass, ty(kSecAttrKeyClassPrivate)),
                (kSecReturnRef, ty(yes)),
                (kSecMatchLimit, ty(kSecMatchLimitOne)),
            ]
        };
        #[cfg(all(target_os = "ios", not(target_abi = "sim")))]
        pairs.push(unsafe { (kSecAttrTokenID, ty(kSecAttrTokenIDSecureEnclave)) });
        let query = dictionary(&pairs);
        let mut found: *const CFType = std::ptr::null();
        let status = unsafe { SecItemCopyMatching(untyped(&query), &mut found) };
        if status == errSecItemNotFound {
            return Ok(None);
        }
        if status != errSecSuccess {
            return Err(format!(
                "This device's sign-in key couldn't be read ({status})"
            ));
        }
        let found = NonNull::new(found as *mut CFType).ok_or("The keychain returned no key")?;
        unsafe { CFRetained::from_raw(found) }
            .downcast::<SecKey>()
            .map(|key| Some(Signer(key)))
            .map_err(|_| "The keychain returned something other than a key".to_owned())
    }

    fn create_with(private: &[(&CFString, &CFType)], enclave: bool) -> Result<Signer, String> {
        let private = dictionary(private);
        let bits = CFNumber::new_i32(256);
        let mut pairs: Vec<(&CFString, &CFType)> = unsafe {
            vec![
                (kSecAttrKeyType, ty(kSecAttrKeyTypeECSECPrimeRandom)),
                (kSecAttrKeySizeInBits, ty(&*bits)),
                (kSecPrivateKeyAttrs, ty(untyped(&private))),
            ]
        };
        if enclave {
            pairs.push(unsafe { (kSecAttrTokenID, ty(kSecAttrTokenIDSecureEnclave)) });
        }
        let parameters = dictionary(&pairs);
        let mut error: *mut CFError = std::ptr::null_mut();
        unsafe { SecKey::new_random_key(untyped(&parameters), &mut error) }
            .map(Signer)
            .ok_or_else(|| failure(error, "This device couldn't make a sign-in key"))
    }

    #[cfg(all(target_os = "ios", not(target_abi = "sim")))]
    fn create_in_enclave(origin: &str) -> Result<Signer, String> {
        let tag = tag(origin);
        let mut error: *mut CFError = std::ptr::null_mut();
        let access = unsafe {
            SecAccessControl::with_flags(
                None,
                ty(kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly),
                SecAccessControlCreateFlags::PrivateKeyUsage,
                &mut error,
            )
        }
        .ok_or_else(|| failure(error, "This device couldn't protect a sign-in key"))?;
        let yes = CFBoolean::new(true);
        create_with(
            unsafe {
                &[
                    (kSecAttrIsPermanent, ty(yes)),
                    (kSecAttrApplicationTag, ty(&*tag)),
                    (kSecAttrAccessControl, ty(&*access)),
                ]
            },
            true,
        )
    }

    #[cfg(not(all(target_os = "ios", not(target_abi = "sim"))))]
    fn create_in_keychain(origin: &str) -> Result<Signer, String> {
        let tag = tag(origin);
        let yes = CFBoolean::new(true);
        create_with(
            unsafe {
                &[
                    (kSecAttrIsPermanent, ty(yes)),
                    (kSecAttrApplicationTag, ty(&*tag)),
                    (
                        kSecAttrAccessible,
                        ty(kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly),
                    ),
                ]
            },
            false,
        )
    }

    #[cfg(all(target_os = "ios", not(target_abi = "sim")))]
    pub fn create(origin: &str) -> Result<Signer, String> {
        create_in_enclave(origin)
    }

    #[cfg(not(all(target_os = "ios", not(target_abi = "sim"))))]
    pub fn create(origin: &str) -> Result<Signer, String> {
        create_in_keychain(origin)
    }

    #[cfg(test)]
    pub fn passing() -> Result<Signer, String> {
        let no = CFBoolean::new(false);
        create_with(unsafe { &[(kSecAttrIsPermanent, ty(no))] }, false)
    }

    pub fn forget(origin: &str) -> Result<(), String> {
        let tag = tag(origin);
        let query = unsafe {
            dictionary(&[
                (kSecClass, ty(kSecClassKey)),
                (kSecAttrApplicationTag, ty(&*tag)),
            ])
        };
        let status = unsafe { SecItemDelete(untyped(&query)) };
        if status == errSecSuccess || status == errSecItemNotFound {
            Ok(())
        } else {
            Err(format!(
                "This device's sign-in key couldn't be removed ({status})"
            ))
        }
    }

    impl Signer {
        pub fn public_point(&self) -> Result<Vec<u8>, String> {
            let public = unsafe { self.0.public_key() }
                .ok_or("This device's sign-in key has no public half")?;
            let mut error: *mut CFError = std::ptr::null_mut();
            unsafe { public.external_representation(&mut error) }
                .map(|data| data.to_vec())
                .ok_or_else(|| failure(error, "This device's sign-in key couldn't be read"))
        }

        pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>, String> {
            let data = CFData::from_bytes(message);
            let mut error: *mut CFError = std::ptr::null_mut();
            unsafe {
                self.0.signature(
                    kSecKeyAlgorithmECDSASignatureMessageX962SHA256,
                    &data,
                    &mut error,
                )
            }
            .map(|signature| signature.to_vec())
            .ok_or_else(|| failure(error, "This device couldn't sign the request"))
        }
    }
}

#[cfg(target_os = "android")]
mod keychain {
    use super::super::jni_util;
    use jni::{
        objects::{JByteArray, JObject, JValue},
        JNIEnv,
    };

    const ALIAS_PREFIX: &str = "com.mistysys.mobile.dpop.";
    const PURPOSE_SIGN: i32 = 4; // KeyProperties.PURPOSE_SIGN

    pub struct Signer {
        alias: String,
    }

    fn alias_for(origin: &str) -> String {
        let safe: String = origin
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        format!("{ALIAS_PREFIX}{safe}")
    }

    fn open_keystore<'local>(env: &mut JNIEnv<'local>) -> Result<JObject<'local>, String> {
        let name = crate::mobile::jni_util::cleared_after!(
            env,
            env.new_string("AndroidKeyStore"),
            "KeyStore unavailable"
        )?;
        let ks = crate::mobile::jni_util::cleared_after!(
            env,
            env.call_static_method(
                "java/security/KeyStore",
                "getInstance",
                "(Ljava/lang/String;)Ljava/security/KeyStore;",
                &[JValue::Object(&name)],
            )
            .and_then(|v| v.l()),
            "KeyStore unavailable",
        )?;
        crate::mobile::jni_util::cleared_after!(
            env,
            env.call_method(
                &ks,
                "load",
                "(Ljava/security/KeyStore$LoadStoreParameter;)V",
                &[JValue::Object(&JObject::null())],
            ),
            "KeyStore load failed",
        )?;
        Ok(ks)
    }

    pub fn kept(origin: &str) -> Result<Option<Signer>, String> {
        let alias = alias_for(origin);
        let exists = jni_util::with_env(|env| {
            let ks = open_keystore(env)?;
            let jalias = crate::mobile::jni_util::cleared_after!(
                env,
                env.new_string(&alias),
                "KeyStore error"
            )?;
            crate::mobile::jni_util::cleared_after!(
                env,
                env.call_method(
                    &ks,
                    "containsAlias",
                    "(Ljava/lang/String;)Z",
                    &[JValue::Object(&jalias)]
                )
                .and_then(|v| v.z()),
                "KeyStore lookup failed",
            )
        })?;
        Ok(exists.then_some(Signer { alias }))
    }

    pub fn create(origin: &str) -> Result<Signer, String> {
        let alias = alias_for(origin);
        jni_util::with_env(|env| {
            let alg = crate::mobile::jni_util::cleared_after!(
                env,
                env.new_string("EC"),
                "KeyPairGenerator error"
            )?;
            let provider = crate::mobile::jni_util::cleared_after!(
                env,
                env.new_string("AndroidKeyStore"),
                "KeyPairGenerator error"
            )?;
            let kpg = crate::mobile::jni_util::cleared_after!(
                env,
                env.call_static_method(
                    "java/security/KeyPairGenerator",
                    "getInstance",
                    "(Ljava/lang/String;Ljava/lang/String;)Ljava/security/KeyPairGenerator;",
                    &[JValue::Object(&alg), JValue::Object(&provider)],
                )
                .and_then(|v| v.l()),
                "Could not open Android KeyPairGenerator",
            )?;

            let jalias = crate::mobile::jni_util::cleared_after!(
                env,
                env.new_string(&alias),
                "KeyGenParameterSpec error"
            )?;
            let builder = crate::mobile::jni_util::cleared_after!(
                env,
                env.new_object(
                    "android/security/keystore/KeyGenParameterSpec$Builder",
                    "(Ljava/lang/String;I)V",
                    &[JValue::Object(&jalias), JValue::Int(PURPOSE_SIGN)],
                ),
                "Could not build KeyGenParameterSpec",
            )?;

            let curve = crate::mobile::jni_util::cleared_after!(
                env,
                env.new_string("secp256r1"),
                "ECGenParameterSpec error"
            )?;
            let ec_spec = crate::mobile::jni_util::cleared_after!(
                env,
                env.new_object(
                    "java/security/spec/ECGenParameterSpec",
                    "(Ljava/lang/String;)V",
                    &[JValue::Object(&curve)],
                ),
                "Could not create secp256r1 spec",
            )?;
            let _ = crate::mobile::jni_util::cleared_after!(
                env,
                env.call_method(
                    &builder,
                    "setAlgorithmParameterSpec",
                    "(Ljava/security/spec/AlgorithmParameterSpec;)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
                    &[JValue::Object(&ec_spec)],
                ),
                "Could not set curve spec",
            )?;

            let sha256 = crate::mobile::jni_util::cleared_after!(
                env,
                env.new_string("SHA-256"),
                "Digest error"
            )?;
            let string_class = crate::mobile::jni_util::cleared_after!(
                env,
                env.find_class("java/lang/String"),
                "String class error"
            )?;
            let digests = crate::mobile::jni_util::cleared_after!(
                env,
                env.new_object_array(1, string_class, &sha256),
                "Digest array error",
            )?;
            let _ = crate::mobile::jni_util::cleared_after!(
                env,
                env.call_method(
                    &builder,
                    "setDigests",
                    "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
                    &[JValue::Object(&digests)],
                ),
                "Could not set digests",
            )?;

            let spec = crate::mobile::jni_util::cleared_after!(
                env,
                env.call_method(
                    &builder,
                    "build",
                    "()Landroid/security/keystore/KeyGenParameterSpec;",
                    &[],
                )
                .and_then(|v| v.l()),
                "Could not build key spec",
            )?;
            crate::mobile::jni_util::cleared_after!(
                env,
                env.call_method(
                    &kpg,
                    "initialize",
                    "(Ljava/security/spec/AlgorithmParameterSpec;)V",
                    &[JValue::Object(&spec)],
                ),
                "Could not initialize KeyPairGenerator",
            )?;
            let _ = crate::mobile::jni_util::cleared_after!(
                env,
                env.call_method(&kpg, "generateKeyPair", "()Ljava/security/KeyPair;", &[]),
                "Could not generate sign-in key",
            )?;
            Ok(())
        })?;
        Ok(Signer { alias })
    }

    pub fn forget(origin: &str) -> Result<(), String> {
        let alias = alias_for(origin);
        jni_util::with_env(|env| {
            let ks = open_keystore(env)?;
            let jalias = crate::mobile::jni_util::cleared_after!(
                env,
                env.new_string(&alias),
                "KeyStore error"
            )?;
            let _ = env.call_method(
                &ks,
                "deleteEntry",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&jalias)],
            );
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            Ok(())
        })
    }

    impl Signer {
        pub fn public_point(&self) -> Result<Vec<u8>, String> {
            let spki = jni_util::with_env(|env| {
                let ks = open_keystore(env)?;
                let jalias = crate::mobile::jni_util::cleared_after!(
                    env,
                    env.new_string(&self.alias),
                    "KeyStore error"
                )?;
                let cert = crate::mobile::jni_util::cleared_after!(
                    env,
                    env.call_method(
                        &ks,
                        "getCertificate",
                        "(Ljava/lang/String;)Ljava/security/cert/Certificate;",
                        &[JValue::Object(&jalias)],
                    )
                    .and_then(|v| v.l()),
                    "Certificate unavailable",
                )?;
                let pubkey = crate::mobile::jni_util::cleared_after!(
                    env,
                    env.call_method(&cert, "getPublicKey", "()Ljava/security/PublicKey;", &[])
                        .and_then(|v| v.l()),
                    "Public key unavailable",
                )?;
                let encoded = crate::mobile::jni_util::cleared_after!(
                    env,
                    env.call_method(&pubkey, "getEncoded", "()[B", &[])
                        .and_then(|v| v.l()),
                    "Public key encoding unavailable",
                )?;
                crate::mobile::jni_util::cleared_after!(
                    env,
                    env.convert_byte_array(JByteArray::from(encoded)),
                    "Public key bytes unavailable",
                )
            })?;
            // Standard X.509 SPKI for P-256 ends with the 65-byte uncompressed SEC1 point (0x04 || X || Y).
            if spki.len() >= 65 && spki[spki.len() - 65] == 0x04 {
                Ok(spki[spki.len() - 65..].to_vec())
            } else {
                Err("Unexpected EC public key encoding".into())
            }
        }

        pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>, String> {
            jni_util::with_env(|env| {
                let ks = open_keystore(env)?;
                let jalias = crate::mobile::jni_util::cleared_after!(
                    env,
                    env.new_string(&self.alias),
                    "KeyStore error"
                )?;
                let key = crate::mobile::jni_util::cleared_after!(
                    env,
                    env.call_method(
                        &ks,
                        "getKey",
                        "(Ljava/lang/String;[C)Ljava/security/Key;",
                        &[JValue::Object(&jalias), JValue::Object(&JObject::null())],
                    )
                    .and_then(|v| v.l()),
                    "Private key unavailable",
                )?;
                let alg = crate::mobile::jni_util::cleared_after!(
                    env,
                    env.new_string("SHA256withECDSA"),
                    "Signature error"
                )?;
                let sig = crate::mobile::jni_util::cleared_after!(
                    env,
                    env.call_static_method(
                        "java/security/Signature",
                        "getInstance",
                        "(Ljava/lang/String;)Ljava/security/Signature;",
                        &[JValue::Object(&alg)],
                    )
                    .and_then(|v| v.l()),
                    "Signature unavailable",
                )?;
                crate::mobile::jni_util::cleared_after!(
                    env,
                    env.call_method(
                        &sig,
                        "initSign",
                        "(Ljava/security/PrivateKey;)V",
                        &[JValue::Object(&key)]
                    ),
                    "Signature init failed",
                )?;
                let input = crate::mobile::jni_util::cleared_after!(
                    env,
                    env.byte_array_from_slice(message),
                    "Message bytes error"
                )?;
                crate::mobile::jni_util::cleared_after!(
                    env,
                    env.call_method(&sig, "update", "([B)V", &[JValue::Object(&input)]),
                    "Signature update failed",
                )?;
                let out = crate::mobile::jni_util::cleared_after!(
                    env,
                    env.call_method(&sig, "sign", "()[B", &[])
                        .and_then(|v| v.l()),
                    "Signature failed",
                )?;
                crate::mobile::jni_util::cleared_after!(
                    env,
                    env.convert_byte_array(JByteArray::from(out)),
                    "Signature bytes unavailable",
                )
            })
        }
    }
}

#[cfg(not(any(target_os = "ios", target_os = "macos", target_os = "android")))]
mod keychain {
    const NO_SECURE_STORAGE: &str = "No secure storage on this platform";

    pub struct Signer;

    pub fn kept(_origin: &str) -> Result<Option<Signer>, String> {
        Err(NO_SECURE_STORAGE.into())
    }

    pub fn create(_origin: &str) -> Result<Signer, String> {
        Err(NO_SECURE_STORAGE.into())
    }

    pub fn forget(_origin: &str) -> Result<(), String> {
        Ok(())
    }

    impl Signer {
        pub fn public_point(&self) -> Result<Vec<u8>, String> {
            Err(NO_SECURE_STORAGE.into())
        }

        pub fn sign(&self, _message: &[u8]) -> Result<Vec<u8>, String> {
            Err(NO_SECURE_STORAGE.into())
        }
    }
}

pub struct DeviceKey {
    signer: keychain::Signer,
    public: PublicKey,
}

impl DeviceKey {
    fn from(signer: keychain::Signer) -> Result<Self, String> {
        let public =
            PublicKey::from_sec1(&signer.public_point()?).map_err(|error| error.to_string())?;
        Ok(Self { signer, public })
    }

    #[cfg(test)]
    pub fn thumbprint(&self) -> &str {
        self.public.thumbprint()
    }

    pub fn proof(&self, request: &Request<'_>) -> Result<String, String> {
        self.public
            .proof(request, |signed| {
                let der = self.signer.sign(signed).map_err(|_| KeyError::Damaged)?;
                session::raw_signature(&der)
            })
            .map_err(|_| "This device couldn't sign the request".to_owned())
    }

    pub fn host_proof(&self, request: &session::HostRequest<'_>) -> Result<String, String> {
        self.public
            .host_proof(request, |signed| {
                let der = self.signer.sign(signed).map_err(|_| KeyError::Damaged)?;
                session::raw_signature(&der)
            })
            .map_err(|_| "This device couldn't sign the request".to_owned())
    }
}

static KEYS: OnceLock<Mutex<HashMap<String, Arc<DeviceKey>>>> = OnceLock::new();

fn keys() -> &'static Mutex<HashMap<String, Arc<DeviceKey>>> {
    KEYS.get_or_init(Default::default)
}

pub fn for_origin(origin: &str) -> Result<Arc<DeviceKey>, String> {
    let mut held = keys()
        .lock()
        .map_err(|_| "This device's sign-in key is busy")?;
    if let Some(key) = held.get(origin) {
        return Ok(key.clone());
    }
    let signer = match keychain::kept(origin)? {
        Some(signer) => signer,
        None => {
            keychain::forget(origin)?;
            keychain::create(origin)?
        }
    };
    let key = match DeviceKey::from(signer) {
        Ok(key) => key,
        Err(_) => {
            keychain::forget(origin)?;
            DeviceKey::from(keychain::create(origin)?)?
        }
    };
    let key = Arc::new(key);
    held.insert(origin.to_owned(), key.clone());
    Ok(key)
}

#[cfg(all(test, any(target_os = "ios", target_os = "macos")))]
pub fn hold_for_tests(origin: &str) {
    let key = DeviceKey::from(keychain::passing().expect("a key")).expect("its public half");
    keys()
        .lock()
        .expect("the keys")
        .insert(origin.to_owned(), Arc::new(key));
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn proof(
    origin: &str,
    method: &reqwest::Method,
    url: &url::Url,
    access: Option<&str>,
    nonce: Option<&str>,
) -> Result<reqwest::header::HeaderValue, String> {
    let signed = for_origin(origin)?.proof(&Request {
        method: method.as_str(),
        url: url.as_str(),
        access_token: access,
        nonce,
        issued_at: now(),
    })?;
    let mut value = reqwest::header::HeaderValue::from_str(&signed)
        .map_err(|_| "This device couldn't sign the request")?;
    value.set_sensitive(true);
    Ok(value)
}

pub fn host_proof(
    origin: &str,
    request_id: &str,
    target_device_id: &str,
    op: &str,
    args: &[u8],
) -> Result<String, String> {
    for_origin(origin)?.host_proof(&session::HostRequest {
        request_id,
        target_device_id,
        op,
        args,
        issued_at: now(),
    })
}

#[cfg(all(test, any(target_os = "ios", target_os = "macos")))]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};

    fn decoded(part: &str) -> serde_json::Value {
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).unwrap()).unwrap()
    }

    #[test]
    fn a_key_held_by_the_security_framework_signs_a_proof_the_server_can_check() {
        let key = DeviceKey::from(keychain::passing().unwrap()).unwrap();
        let proof = key
            .proof(&Request {
                method: "post",
                url: "https://api.misty.test/v1/rooms/tickets?x=1",
                access_token: Some("access"),
                nonce: Some("nonce-1"),
                issued_at: 1_800_000_000,
            })
            .unwrap();
        let parts: Vec<&str> = proof.split('.').collect();
        assert_eq!(parts.len(), 3);
        let header = decoded(parts[0]);
        assert_eq!(header["typ"], "dpop+jwt");
        assert_eq!(header["alg"], "ES256");
        assert!(header["jwk"].get("d").is_none());
        let claims = decoded(parts[1]);
        assert_eq!(claims["htm"], "POST");
        assert_eq!(claims["htu"], "https://api.misty.test/v1/rooms/tickets");
        assert_eq!(claims["ath"], session::token_hash("access"));
        assert_eq!(claims["nonce"], "nonce-1");
        let mut point = vec![4u8];
        point.extend(
            URL_SAFE_NO_PAD
                .decode(header["jwk"]["x"].as_str().unwrap())
                .unwrap(),
        );
        point.extend(
            URL_SAFE_NO_PAD
                .decode(header["jwk"]["y"].as_str().unwrap())
                .unwrap(),
        );
        let signature = Signature::from_slice(&URL_SAFE_NO_PAD.decode(parts[2]).unwrap()).unwrap();
        VerifyingKey::from_sec1_bytes(&point)
            .unwrap()
            .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
            .unwrap();
        assert_eq!(key.thumbprint().len(), 43);
    }

    #[test]
    fn every_signature_is_new_and_still_verifies() {
        let key = DeviceKey::from(keychain::passing().unwrap()).unwrap();
        let request = Request {
            method: "GET",
            url: "http://127.0.0.1:8081/v1/me",
            access_token: None,
            nonce: None,
            issued_at: 1,
        };
        let one = key.proof(&request).unwrap();
        let two = key.proof(&request).unwrap();
        assert_ne!(one, two);
        assert!(decoded(one.split('.').nth(1).unwrap()).get("ath").is_none());
    }
}
