use std::collections::BTreeMap;

use sources::{bytes::ByteProvider, cloud};

fn s3() -> Option<(BTreeMap<String, String>, BTreeMap<String, String>)> {
    let endpoint = std::env::var("MISTY_TEST_S3_ENDPOINT").ok()?;
    let options = BTreeMap::from([
        (
            "bucket".to_owned(),
            std::env::var("MISTY_TEST_S3_BUCKET").unwrap_or("misty".into()),
        ),
        ("endpoint".to_owned(), endpoint),
        ("region".to_owned(), "us-east-1".to_owned()),
    ]);
    let secrets = BTreeMap::from([
        (
            "access_key_id".to_owned(),
            std::env::var("MISTY_TEST_S3_KEY").ok()?,
        ),
        (
            "secret_access_key".to_owned(),
            std::env::var("MISTY_TEST_S3_SECRET").ok()?,
        ),
    ]);
    Some((options, secrets))
}

#[tokio::test(flavor = "multi_thread")]
async fn writes_are_conditional_and_deletes_go_to_trash() {
    let Some((options, secrets)) = s3() else {
        eprintln!("MISTY_TEST_S3_ENDPOINT isn't set: skipped");
        return;
    };
    let run = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = format!("/run-{run}/");
    let provider = cloud::CloudProvider::from_parts("s3", &root, &options, &secrets).unwrap();
    assert!(provider.conditional());
    let created = provider
        .write_if("notes/plan.md", b"first".to_vec(), None)
        .await
        .unwrap();
    assert!(provider
        .write_if("notes/plan.md", b"again".to_vec(), None)
        .await
        .is_err());
    let etag = created.etag.clone().expect("an etag");
    assert!(provider
        .write_if("notes/plan.md", b"stale".to_vec(), Some("\"nope\""))
        .await
        .is_err());
    let changed = provider
        .write_if("notes/plan.md", b"second".to_vec(), Some(&etag))
        .await
        .unwrap();
    assert_ne!(changed.etag, created.etag);
    assert_eq!(
        provider.read_range("notes/plan.md", 0, 100).await.unwrap(),
        b"second"
    );
    assert_eq!(
        provider.read_range("notes/plan.md", 1, 3).await.unwrap(),
        b"eco"
    );
    let listed = provider.list("notes").await.unwrap();
    assert!(listed.iter().any(|item| item.name == "plan.md"));
    let held = provider.trash("notes/plan.md").await.unwrap();
    assert!(held.starts_with(".trash/"));
    assert!(provider.stat("notes/plan.md").await.is_err());
    assert!(provider.stat(&held).await.is_ok());
    let walked = provider.walk().await.unwrap();
    assert!(!walked.iter().any(|item| item.path.starts_with(".trash")));
}
