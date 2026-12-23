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

/// Tests keep secrets in memory, so they never touch the keychain of the computer they run on.
#[cfg(any(test, not(target_vendor = "apple")))]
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

#[cfg(any(test, not(target_vendor = "apple")))]
pub use memory::{delete, read, write};
