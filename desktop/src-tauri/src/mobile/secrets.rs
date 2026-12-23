#[cfg(all(any(target_os = "ios", target_os = "macos"), not(test)))]
mod keychain {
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

    fn untyped(dict: &CFDictionary<CFString, CFType>) -> &CFDictionary {
        dict.as_ref()
    }

    pub fn read(name: &str) -> Result<Option<String>, String> {
        let service = CFString::from_str(SERVICE);
        let account = CFString::from_str(name);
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
            return Err(format!("Keychain read failed ({status})"));
        }
        let found = NonNull::new(found as *mut CFType).ok_or("Keychain returned nothing")?;
        let data = unsafe { CFRetained::from_raw(found) }
            .downcast::<CFData>()
            .map_err(|_| "Keychain returned an unexpected item".to_owned())?;
        String::from_utf8(data.to_vec())
            .map(Some)
            .map_err(|_| "Keychain item is not text".to_owned())
    }

    pub fn write(name: &str, value: &str) -> Result<(), String> {
        let service = CFString::from_str(SERVICE);
        let account = CFString::from_str(name);
        let data = CFData::from_bytes(value.as_bytes());
        let (query, changes) = unsafe {
            (
                dictionary(&[
                    (kSecClass, ty(kSecClassGenericPassword)),
                    (kSecAttrService, ty(&*service)),
                    (kSecAttrAccount, ty(&*account)),
                ]),
                dictionary(&[
                    (kSecValueData, ty(&*data)),
                    (
                        kSecAttrAccessible,
                        ty(kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly),
                    ),
                ]),
            )
        };
        let status = unsafe { SecItemUpdate(untyped(&query), untyped(&changes)) };
        if status == errSecSuccess {
            return Ok(());
        }
        if status != errSecItemNotFound {
            return Err(format!("Keychain update failed ({status})"));
        }
        let item = unsafe {
            dictionary(&[
                (kSecClass, ty(kSecClassGenericPassword)),
                (kSecAttrService, ty(&*service)),
                (kSecAttrAccount, ty(&*account)),
                (kSecValueData, ty(&*data)),
                (
                    kSecAttrAccessible,
                    ty(kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly),
                ),
            ])
        };
        let status = unsafe { SecItemAdd(untyped(&item), std::ptr::null_mut()) };
        if status == errSecSuccess {
            Ok(())
        } else {
            Err(format!("Keychain add failed ({status})"))
        }
    }

    pub fn delete(name: &str) -> Result<(), String> {
        let service = CFString::from_str(SERVICE);
        let account = CFString::from_str(name);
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
            Err(format!("Keychain delete failed ({status})"))
        }
    }
}

#[cfg(all(any(target_os = "ios", target_os = "macos"), not(test)))]
pub use keychain::{delete, read, write};

#[cfg(all(target_os = "android", not(test)))]
mod android_keystore {
    use super::super::jni_util;
    use jni::{
        objects::{JByteArray, JObject, JValue},
        JNIEnv,
    };
    use std::path::PathBuf;

    const KEY_ALIAS: &str = "com.mistysys.mobile.secrets.aes";
    const PURPOSE_ENCRYPT_DECRYPT: i32 = 1 | 2;
    const GCM_TAG_BITS: i32 = 128;

    fn context<'local>(env: &mut JNIEnv<'local>) -> Result<JObject<'local>, String> {
        let ctx = ndk_context::android_context();
        let obj = unsafe { JObject::from_raw(ctx.context().cast()) };
        if obj.is_null() {
            return Err("Android context unavailable".into());
        }
        jni_util::cleared_after!(env, env.new_local_ref(&obj), "Android context unavailable")
    }

    fn secret_path(env: &mut JNIEnv, name: &str) -> Result<PathBuf, String> {
        let ctx = context(env)?;
        let dir = jni_util::no_backup_files_dir(env, &ctx)?;
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        Ok(dir.join(format!("misty-secret-{safe}.bin")))
    }

    fn secret_key<'local>(env: &mut JNIEnv<'local>) -> Result<JObject<'local>, String> {
        let provider =
            jni_util::cleared_after!(env, env.new_string("AndroidKeyStore"), "KeyStore error")?;
        let ks = jni_util::cleared_after!(
            env,
            env.call_static_method(
                "java/security/KeyStore",
                "getInstance",
                "(Ljava/lang/String;)Ljava/security/KeyStore;",
                &[JValue::Object(&provider)],
            )
            .and_then(|v| v.l()),
            "KeyStore unavailable",
        )?;
        jni_util::cleared_after!(
            env,
            env.call_method(
                &ks,
                "load",
                "(Ljava/security/KeyStore$LoadStoreParameter;)V",
                &[JValue::Object(&JObject::null())],
            ),
            "KeyStore load failed",
        )?;
        let jalias = jni_util::cleared_after!(env, env.new_string(KEY_ALIAS), "KeyStore error")?;
        let exists = jni_util::cleared_after!(
            env,
            env.call_method(
                &ks,
                "containsAlias",
                "(Ljava/lang/String;)Z",
                &[JValue::Object(&jalias)]
            )
            .and_then(|v| v.z()),
            "KeyStore check failed",
        )?;
        if !exists {
            let aes = jni_util::cleared_after!(env, env.new_string("AES"), "KeyGenerator error")?;
            let kg = jni_util::cleared_after!(
                env,
                env.call_static_method(
                    "javax/crypto/KeyGenerator",
                    "getInstance",
                    "(Ljava/lang/String;Ljava/lang/String;)Ljavax/crypto/KeyGenerator;",
                    &[JValue::Object(&aes), JValue::Object(&provider)],
                )
                .and_then(|v| v.l()),
                "KeyGenerator unavailable",
            )?;
            let builder = jni_util::cleared_after!(
                env,
                env.new_object(
                    "android/security/keystore/KeyGenParameterSpec$Builder",
                    "(Ljava/lang/String;I)V",
                    &[
                        JValue::Object(&jalias),
                        JValue::Int(PURPOSE_ENCRYPT_DECRYPT)
                    ],
                ),
                "KeyGenParameterSpec builder failed",
            )?;
            let str_cls = jni_util::cleared_after!(
                env,
                env.find_class("java/lang/String"),
                "String class error"
            )?;
            let gcm = jni_util::cleared_after!(env, env.new_string("GCM"), "GCM error")?;
            let modes = jni_util::cleared_after!(
                env,
                env.new_object_array(1, &str_cls, &gcm),
                "Modes error"
            )?;
            let _ = jni_util::cleared_after!(
                env,
                env.call_method(
                    &builder,
                    "setBlockModes",
                    "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
                    &[JValue::Object(&modes)],
                ),
                "setBlockModes failed",
            )?;
            let nopad =
                jni_util::cleared_after!(env, env.new_string("NoPadding"), "Padding error")?;
            let paddings = jni_util::cleared_after!(
                env,
                env.new_object_array(1, &str_cls, &nopad),
                "Paddings error"
            )?;
            let _ = jni_util::cleared_after!(
                env,
                env.call_method(
                    &builder,
                    "setEncryptionPaddings",
                    "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
                    &[JValue::Object(&paddings)],
                ),
                "setEncryptionPaddings failed",
            )?;
            let spec = jni_util::cleared_after!(
                env,
                env.call_method(
                    &builder,
                    "build",
                    "()Landroid/security/keystore/KeyGenParameterSpec;",
                    &[],
                )
                .and_then(|v| v.l()),
                "KeyGenParameterSpec build failed",
            )?;
            jni_util::cleared_after!(
                env,
                env.call_method(
                    &kg,
                    "init",
                    "(Ljava/security/spec/AlgorithmParameterSpec;)V",
                    &[JValue::Object(&spec)],
                ),
                "KeyGenerator init failed",
            )?;
            let _ = jni_util::cleared_after!(
                env,
                env.call_method(&kg, "generateKey", "()Ljavax/crypto/SecretKey;", &[]),
                "SecretKey generation failed",
            )?;
        }
        jni_util::cleared_after!(
            env,
            env.call_method(
                &ks,
                "getKey",
                "(Ljava/lang/String;[C)Ljava/security/Key;",
                &[JValue::Object(&jalias), JValue::Object(&JObject::null())],
            )
            .and_then(|v| v.l()),
            "SecretKey load failed",
        )
    }

    pub fn read(name: &str) -> Result<Option<String>, String> {
        jni_util::with_env(|env| {
            let path = secret_path(env, name)?;
            let blob = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(err) => return Err(format!("Secret read failed: {err}")),
            };
            if blob.len() < 13 {
                return Ok(None);
            }
            let iv_len = blob[0] as usize;
            if blob.len() <= 1 + iv_len {
                return Ok(None);
            }
            let iv = &blob[1..1 + iv_len];
            let ciphertext = &blob[1 + iv_len..];
            let key = secret_key(env)?;
            let xform =
                jni_util::cleared_after!(env, env.new_string("AES/GCM/NoPadding"), "Cipher error")?;
            let cipher = jni_util::cleared_after!(
                env,
                env.call_static_method(
                    "javax/crypto/Cipher",
                    "getInstance",
                    "(Ljava/lang/String;)Ljavax/crypto/Cipher;",
                    &[JValue::Object(&xform)],
                )
                .and_then(|v| v.l()),
                "Cipher unavailable",
            )?;
            let jiv = jni_util::cleared_after!(env, env.byte_array_from_slice(iv), "IV error")?;
            let spec = jni_util::cleared_after!(
                env,
                env.new_object(
                    "javax/crypto/spec/GCMParameterSpec",
                    "(I[B)V",
                    &[JValue::Int(GCM_TAG_BITS), JValue::Object(&jiv)],
                ),
                "GCMParameterSpec error",
            )?;
            jni_util::cleared_after!(
                env,
                env.call_method(
                    &cipher,
                    "init",
                    "(ILjava/security/Key;Ljava/security/spec/AlgorithmParameterSpec;)V",
                    &[JValue::Int(2), JValue::Object(&key), JValue::Object(&spec)],
                ),
                "Cipher init failed",
            )?;
            let jct = jni_util::cleared_after!(
                env,
                env.byte_array_from_slice(ciphertext),
                "Ciphertext error"
            )?;
            let plain = jni_util::cleared_after!(
                env,
                env.call_method(&cipher, "doFinal", "([B)[B", &[JValue::Object(&jct)])
                    .and_then(|v| v.l()),
                "Secret decryption failed",
            )?;
            let bytes = jni_util::cleared_after!(
                env,
                env.convert_byte_array(JByteArray::from(plain)),
                "Secret bytes error",
            )?;
            String::from_utf8(bytes)
                .map(Some)
                .map_err(|_| "Secret is not UTF-8".to_owned())
        })
    }

    pub fn write(name: &str, value: &str) -> Result<(), String> {
        jni_util::with_env(|env| {
            let path = secret_path(env, name)?;
            let key = secret_key(env)?;
            let xform =
                jni_util::cleared_after!(env, env.new_string("AES/GCM/NoPadding"), "Cipher error")?;
            let cipher = jni_util::cleared_after!(
                env,
                env.call_static_method(
                    "javax/crypto/Cipher",
                    "getInstance",
                    "(Ljava/lang/String;)Ljavax/crypto/Cipher;",
                    &[JValue::Object(&xform)],
                )
                .and_then(|v| v.l()),
                "Cipher unavailable",
            )?;
            jni_util::cleared_after!(
                env,
                env.call_method(
                    &cipher,
                    "init",
                    "(ILjava/security/Key;)V",
                    &[JValue::Int(1), JValue::Object(&key)],
                ),
                "Cipher init failed",
            )?;
            let jiv = jni_util::cleared_after!(
                env,
                env.call_method(&cipher, "getIV", "()[B", &[])
                    .and_then(|v| v.l()),
                "IV unavailable",
            )?;
            let iv = jni_util::cleared_after!(
                env,
                env.convert_byte_array(JByteArray::from(jiv)),
                "IV bytes error"
            )?;
            let jpt = jni_util::cleared_after!(
                env,
                env.byte_array_from_slice(value.as_bytes()),
                "Plaintext error"
            )?;
            let jct = jni_util::cleared_after!(
                env,
                env.call_method(&cipher, "doFinal", "([B)[B", &[JValue::Object(&jpt)])
                    .and_then(|v| v.l()),
                "Secret encryption failed",
            )?;
            let ct = jni_util::cleared_after!(
                env,
                env.convert_byte_array(JByteArray::from(jct)),
                "Ciphertext bytes error"
            )?;
            let mut blob = Vec::with_capacity(1 + iv.len() + ct.len());
            blob.push(iv.len() as u8);
            blob.extend_from_slice(&iv);
            blob.extend_from_slice(&ct);
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(&path, blob).map_err(|err| format!("Secret write failed: {err}"))
        })
    }

    pub fn delete(name: &str) -> Result<(), String> {
        jni_util::with_env(|env| {
            let path = secret_path(env, name)?;
            match std::fs::remove_file(path) {
                Ok(()) => Ok(()),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(err) => Err(format!("Secret delete failed: {err}")),
            }
        })
    }
}

#[cfg(all(target_os = "android", not(test)))]
pub use android_keystore::{delete, read, write};

#[cfg(all(
    not(any(target_os = "ios", target_os = "macos", target_os = "android")),
    not(test)
))]
const NO_SECURE_STORAGE: &str = "No secure storage on this platform";

#[cfg(all(
    not(any(target_os = "ios", target_os = "macos", target_os = "android")),
    not(test)
))]
pub fn read(_name: &str) -> Result<Option<String>, String> {
    Err(NO_SECURE_STORAGE.into())
}

#[cfg(all(
    not(any(target_os = "ios", target_os = "macos", target_os = "android")),
    not(test)
))]
pub fn write(_name: &str, _value: &str) -> Result<(), String> {
    Err(NO_SECURE_STORAGE.into())
}

#[cfg(all(
    not(any(target_os = "ios", target_os = "macos", target_os = "android")),
    not(test)
))]
pub fn delete(_name: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
pub use memory::{delete, read, write};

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
            .unwrap_or_else(|poisoned| poisoned.into_inner())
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
