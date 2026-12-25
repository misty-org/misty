//! What earlier versions kept in the phone's keychain and this one no longer uses: storage accounts
//! and an OpenRouter key.

use crate::keychain;
use serde_json::Value;

const PLACES: &str = "storage-places";

/// The keychain outlives an app that was deleted, so a new install forgets these too.
pub fn forget() {
    let places = keychain::read(PLACES).ok().flatten().unwrap_or_default();
    for place in serde_json::from_str::<Vec<Value>>(&places).unwrap_or_default() {
        if let Some(id) = place["id"].as_str() {
            let _ = keychain::delete(&format!("storage-{id}"));
        }
    }
    for name in [
        PLACES,
        "storage-clients",
        "storage-google-client",
        "openrouter",
    ] {
        let _ = keychain::delete(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_install_forgets_old_storage_accounts_and_keys() {
        let kept = [
            "storage-one",
            "storage-clients",
            "storage-google-client",
            "openrouter",
        ];
        for name in kept {
            keychain::write(name, "secret").unwrap();
        }
        keychain::write(PLACES, r#"[{ "id": "one", "service": "s3" }]"#).unwrap();
        forget();
        for name in kept.into_iter().chain([PLACES]) {
            assert_eq!(keychain::read(name).unwrap(), None, "{name}");
        }
    }
}
