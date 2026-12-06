use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};
use rand::Rng;

use crate::account::credential_store;
use crate::app::error::{APIError, APIResult};

const DEVICE_KEY_SERVICE: &str = "com.misty.connected-devices.endpoint";
static DEVICE_KEY_CACHE: LazyLock<Mutex<HashMap<String, [u8; 32]>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn load_or_create(account_id: &str, local_device_id: &str) -> APIResult<[u8; 32]> {
    validate_identity_scope(account_id, local_device_id)?;
    let scope = format!("{account_id}:{local_device_id}");
    if let Some(bytes) = DEVICE_KEY_CACHE
        .lock()
        .ok()
        .and_then(|cache| cache.get(&scope).copied())
    {
        return Ok(bytes);
    }
    let bytes = match credential_store::load(DEVICE_KEY_SERVICE, &scope).map_err(|error| {
        APIError::Message(format!("Could not read this device's identity: {error}"))
    })? {
        Some(encoded) => {
            let decoded = STANDARD_NO_PAD
                .decode(encoded)
                .map_err(|_| APIError::Message("This device's identity is damaged.".to_owned()))?;
            decoded
                .try_into()
                .map_err(|_| APIError::Message("This device's identity is damaged.".to_owned()))?
        }
        None => {
            let mut bytes = [0u8; 32];
            rand::rng().fill_bytes(&mut bytes);
            credential_store::store(DEVICE_KEY_SERVICE, &scope, &STANDARD_NO_PAD.encode(bytes))
                .map_err(|error| {
                    APIError::Message(format!("Could not secure this device's identity: {error}"))
                })?;
            bytes
        }
    };
    if let Ok(mut cache) = DEVICE_KEY_CACHE.lock() {
        cache.insert(scope, bytes);
    }
    Ok(bytes)
}

fn validate_identity_scope(account_id: &str, device_id: &str) -> APIResult<()> {
    let valid_account = (1..=128).contains(&account_id.len())
        && account_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_-".contains(character));
    let rest = device_id
        .strip_prefix("device_")
        .or_else(|| device_id.strip_prefix("dev_"));
    let valid_device = (14..=80).contains(&device_id.len())
        && rest.is_some_and(|rest| {
            !rest.is_empty()
                && rest
                    .chars()
                    .all(|character| character.is_ascii_hexdigit() || character == '-')
        });
    if valid_account && valid_device {
        Ok(())
    } else {
        Err(APIError::Message(
            "This device's identity scope is invalid.".to_owned(),
        ))
    }
}
