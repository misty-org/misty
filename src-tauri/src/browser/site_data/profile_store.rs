#[cfg(target_os = "macos")]
use ::files::fs;
const ORIGINAL_STORE_ID: [u8; 16] = [
    0x68, 0x25, 0x8f, 0x34, 0x88, 0x8a, 0x4a, 0xbd, 0xa6, 0x21, 0x8f, 0x4c, 0xe2, 0x63, 0x71, 0x96,
];

pub(crate) fn original_store_identity() -> String {
    let mut identity: String = ORIGINAL_STORE_ID
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    identity.push_str(&"0".repeat(32));
    identity
}

pub(crate) fn store_home(
    home: &std::path::Path,
    store: Option<&str>,
) -> Result<std::path::PathBuf, String> {
    data_store_identifier(store)?;
    let name = store
        .filter(|value| *value != original_store_identity())
        .unwrap_or("default");
    Ok(home.join("profiles").join(name).join("webview"))
}

pub fn webkit_store_identifier(store: Option<&str>) -> Result<[u8; 16], String> {
    Ok(for_profile(
        data_store_identifier(store)?,
        ::files::paths::profile(),
    ))
}

fn for_profile(identifier: [u8; 16], profile: &::files::paths::Profile) -> [u8; 16] {
    use sha2::{Digest, Sha256};
    if matches!(profile, ::files::paths::Profile::Release { .. }) {
        return identifier;
    }
    let mut hash = Sha256::new();
    hash.update(b"misty-webkit-store\0");
    hash.update(profile.relative().to_string_lossy().as_bytes());
    hash.update(b"\0");
    hash.update(identifier);
    let mut mixed = [0; 16];
    mixed.copy_from_slice(&hash.finalize()[..16]);
    mixed
}

pub fn data_store_identifier(store: Option<&str>) -> Result<[u8; 16], String> {
    let Some(store) = store else {
        return Ok(ORIGINAL_STORE_ID);
    };
    if store.len() != 64
        || !store
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("Invalid website data store.".to_owned());
    }
    let mut identifier = [0; 16];
    for (index, byte) in identifier.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&store[index * 2..index * 2 + 2], 16)
            .map_err(|_| "Invalid website data store.".to_owned())?;
    }
    Ok(identifier)
}

#[cfg(test)]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
mod tests {
    use super::*;

    #[test]
    fn preserves_legacy_store_and_derives_distinct_account_stores() {
        assert_eq!(data_store_identifier(None).unwrap(), ORIGINAL_STORE_ID);
        assert_eq!(
            data_store_identifier(Some(&original_store_identity())).unwrap(),
            ORIGINAL_STORE_ID
        );
        assert_eq!(
            data_store_identifier(Some(&"01".repeat(32))).unwrap(),
            [1; 16]
        );
        assert_ne!(
            data_store_identifier(Some(&"02".repeat(32))).unwrap(),
            [1; 16]
        );
        let home = std::path::Path::new("/home/me/.misty");
        assert_eq!(
            store_home(home, None).unwrap(),
            store_home(home, Some(&original_store_identity())).unwrap()
        );
        assert_eq!(
            store_home(home, None).unwrap(),
            home.join("profiles").join("default").join("webview")
        );
        assert_eq!(
            store_home(home, Some(&"01".repeat(32))).unwrap(),
            home.join("profiles").join("01".repeat(32)).join("webview")
        );
    }

    #[test]
    fn rejects_paths_aliases_and_malformed_identities() {
        for value in [
            "../private",
            "",
            "../../browser-store",
            &"0".repeat(63),
            &"0".repeat(65),
            &"A".repeat(64),
            &"g".repeat(64),
            &"é".repeat(32),
        ] {
            assert!(
                data_store_identifier(Some(value)).is_err(),
                "accepted {value}"
            );
            assert!(store_home(std::path::Path::new("/x"), Some(value)).is_err());
        }
    }

    #[test]
    fn release_builds_share_a_store_and_dev_builds_get_their_own() {
        use ::files::paths::Profile;
        let shared = data_store_identifier(Some(&"01".repeat(32))).unwrap();
        let beta = ::files::paths::profile_for("0.1.0-beta.1", false, None);
        let stable = ::files::paths::profile_for("0.2.0", false, None);
        assert_eq!(for_profile(shared, &beta), shared);
        assert_eq!(for_profile(shared, &stable), shared);
        let dev = for_profile(shared, &Profile::Dev("default".into()));
        let work = for_profile(shared, &Profile::Dev("work".into()));
        assert_ne!(dev, shared);
        assert_ne!(dev, work);
    }

}
