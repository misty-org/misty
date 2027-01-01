//! The master key: 32 random bytes that encrypt every secret in `misty.db`.
//! Release builds keep it in the OS keychain (service `com.mistysys.desktop`: macOS Keychain,
//! Windows Credential Manager). On Linux they keep it in a file only its owner can open. Debug builds
//! keep it in a private file next to the database, so a rebuild's new code signature never prompts.
use std::{io, sync::Mutex};
use zeroize::Zeroizing;

#[cfg(all(unix, any(test, not(any(debug_assertions, target_vendor = "apple")))))]
#[path = "key_file.rs"]
mod key_file;

pub(crate) type Key = Zeroizing<[u8; 32]>;

#[cfg(all(not(debug_assertions), any(target_vendor = "apple", windows)))]
const SERVICE: &str = "com.mistysys.desktop";

static CACHED: Mutex<Option<Key>> = Mutex::new(None);

/// The master key, created on first use and held in memory afterward.
pub(crate) fn get() -> io::Result<Key> {
    let mut cached = CACHED
        .lock()
        .map_err(|_| io::Error::other("Master key lock"))?;
    if let Some(key) = cached.as_ref() {
        return Ok(Zeroizing::new(**key));
    }
    let key = load_or_create()?;
    *cached = Some(Zeroizing::new(*key));
    Ok(key)
}

/// The key of the program that keeps its data in `folder`. It is never made here.
#[cfg(debug_assertions)]
pub(crate) fn kept_in(folder: &std::path::Path) -> io::Result<Key> {
    let text = Zeroizing::new(std::fs::read_to_string(folder.join("dev-master.key"))?);
    decode(&Zeroizing::new(
        hex::decode(text.trim()).map_err(io::Error::other)?,
    ))
}

#[cfg(all(unix, not(any(debug_assertions, target_vendor = "apple"))))]
pub(crate) fn kept_in(folder: &std::path::Path) -> io::Result<Key> {
    key_file::load(&folder.join("key"))
}

/// The system's keychain has one key for all of Misty's programs.
#[cfg(all(not(debug_assertions), any(target_vendor = "apple", windows)))]
pub(crate) fn kept_in(_folder: &std::path::Path) -> io::Result<Key> {
    get()
}

fn random_key() -> io::Result<Key> {
    use chacha20poly1305::aead::{rand_core::RngCore, OsRng};
    let mut bytes = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(bytes.as_mut());
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> io::Result<Key> {
    let array: [u8; 32] = bytes
        .try_into()
        .map_err(|_| io::Error::other("The stored master key is not 32 bytes"))?;
    Ok(Zeroizing::new(array))
}

#[cfg(debug_assertions)]
fn load_or_create() -> io::Result<Key> {
    use std::io::Write;
    let path = super::data_dir()?.join("dev-master.key");
    match std::fs::read_to_string(&path) {
        Ok(text) => return decode(&hex::decode(text.trim()).map_err(io::Error::other)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => (),
        Err(error) => return Err(error),
    }
    let key = random_key()?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(&path) {
        Ok(mut file) => {
            file.write_all(hex::encode(key.as_ref()).as_bytes())?;
            file.sync_all()?;
            Ok(key)
        }
        // Another process created it first: use theirs.
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            decode(&hex::decode(std::fs::read_to_string(&path)?.trim()).map_err(io::Error::other)?)
        }
        Err(error) => Err(error),
    }
}

#[cfg(not(any(debug_assertions, target_vendor = "apple", windows)))]
fn load_or_create() -> io::Result<Key> {
    key_file::load_or_create(&super::data_dir()?.join("key"))
}

#[cfg(all(not(debug_assertions), any(target_vendor = "apple", windows)))]
fn load_or_create() -> io::Result<Key> {
    let entry = keyring::Entry::new(SERVICE, "master-key").map_err(keychain_error)?;
    match entry.get_secret() {
        Ok(bytes) => return decode(&bytes),
        Err(keyring::Error::NoEntry) => (),
        Err(error) => return Err(keychain_error(error)),
    }
    let key = random_key()?;
    entry.set_secret(key.as_ref()).map_err(keychain_error)?;
    // Read it back: if another process won the race, use the stored key.
    decode(&entry.get_secret().map_err(keychain_error)?)
}

#[cfg(all(not(debug_assertions), any(target_vendor = "apple", windows)))]
fn keychain_error(error: keyring::Error) -> io::Error {
    io::Error::other(format!(
        "Misty could not use the system keychain (service {SERVICE}): {error}. \
         Unlock or enable it, then restart Misty."
    ))
}

#[cfg(test)]
pub(crate) fn random_for_tests() -> Key {
    random_key().unwrap()
}
