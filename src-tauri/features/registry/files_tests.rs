use super::*;

fn file_of(bytes: &[u8]) -> RegistryFile {
    let sha256 = hex::encode(Sha256::digest(bytes));
    RegistryFile {
        url: format!("{BLOBS}{sha256}"),
        sha256,
        size: bytes.len() as u64,
    }
}

#[tokio::test]
async fn a_kept_blob_is_used_only_while_it_matches_its_checksum() {
    let body = format!("bundle {}", std::process::id()).into_bytes();
    let file = file_of(&body);
    let cached = cache_dir().unwrap().join(&file.sha256);
    std::fs::create_dir_all(cached.parent().unwrap()).unwrap();
    std::fs::write(&cached, &body).unwrap();

    assert_eq!(blob(&file, 1 << 20).await.unwrap(), body);

    let too_small = blob(&file, 1).await.unwrap_err();
    assert_eq!(too_small, "The registry names a file Misty won't take.");
    let elsewhere = RegistryFile {
        url: "https://example.invalid/blob".into(),
        ..file.clone()
    };
    assert!(blob(&elsewhere, 1 << 20).await.is_err());
    let unnamed = RegistryFile {
        sha256: "not-hex".into(),
        url: format!("{BLOBS}not-hex"),
        ..file
    };
    assert!(blob(&unnamed, 1 << 20).await.is_err());
}

#[tokio::test]
async fn a_kept_script_is_read_back_only_when_it_is_the_named_text() {
    let body = format!("export const id = {};", std::process::id()).into_bytes();
    let file = file_of(&body);
    let cached = cache_dir().unwrap().join(format!("{}.js", file.sha256));
    std::fs::create_dir_all(cached.parent().unwrap()).unwrap();
    std::fs::write(&cached, &body).unwrap();

    assert_eq!(script(&file).await.unwrap().into_bytes(), body);
    let huge = RegistryFile {
        size: MAX_SCRIPT_BYTES + 1,
        ..file.clone()
    };
    assert_eq!(
        script(&huge).await.unwrap_err(),
        "The registry names a script Misty won't take."
    );
}

#[test]
fn bytes_are_checked_against_size_and_hash() {
    let file = file_of(b"text");
    assert_eq!(checked(&file, b"text".to_vec()).unwrap(), "text");
    assert!(checked(&file, b"txet".to_vec()).is_err());
    assert!(checked(&file, b"longer".to_vec()).is_err());
    let binary = file_of(&[0xff, 0xfe]);
    assert_eq!(
        checked(&binary, vec![0xff, 0xfe]).unwrap_err(),
        "A script from the registry isn't text."
    );
    assert!(matches_blob(&file, b"text"));
    assert!(!matches_blob(&file, b"tex"));
}
