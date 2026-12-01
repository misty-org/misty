use super::*;

#[test]
fn only_a_profile_window_connects_apps() {
    let refused = person_of("settings").unwrap_err();
    assert_eq!(refused.code, "not_allowed");
    assert!(refused.message.contains("connect apps"));
    assert_eq!(
        person_of("window-5151").unwrap(),
        super::super::super::SIGNED_OUT
    );
    crate::agents::run_control::windows::note_window("window-5152", "acct-5");
    assert_eq!(person_of("window-5152").unwrap(), "acct-5");
}

#[test]
fn only_secure_addresses_are_checked_and_at_most_forty() {
    let mut urls = vec![
        "http://plain.example".to_owned(),
        "ftp://files.example".to_owned(),
    ];
    urls.extend((0..50).map(|n| format!("https://maker{n}.example/mcp")));
    let kept = checkable(urls);
    assert_eq!(kept.len(), MAX_CHECKS);
    assert_eq!(kept[0], "https://maker0.example/mcp");
    assert!(kept.iter().all(|url| url.starts_with("https://")));
    assert!(checkable(Vec::new()).is_empty());
}

#[test]
fn a_connection_needs_a_secure_address_and_a_name() {
    let (name, done) = connect_request(
        "https://mcp.maker.example",
        "  Maker  ",
        Some("https://misty.example/done"),
    )
    .unwrap();
    assert_eq!(name, "Maker");
    assert_eq!(done.as_deref(), Some("https://misty.example/done"));
    let long = "x".repeat(80);
    let (name, done) = connect_request("https://mcp.maker.example", &long, None).unwrap();
    assert_eq!(name.chars().count(), 60);
    assert!(done.is_none());
    let (_, done) = connect_request(
        "https://mcp.maker.example",
        "Maker",
        Some("https://misty.example/done?token=1"),
    )
    .unwrap();
    assert!(done.is_none());
    assert_eq!(
        connect_request("http://mcp.maker.example", "Maker", None)
            .unwrap_err()
            .code,
        "invalid_request"
    );
    assert_eq!(
        connect_request("https://mcp.maker.example", "   ", None)
            .unwrap_err()
            .message,
        "That app can't be connected."
    );
}

#[tokio::test]
async fn the_catalog_pages_through_makers_without_a_search() {
    let first = catalog_for("", 0).await.unwrap();
    assert!(first.total > 0);
    assert_eq!(first.apps.len(), first.total.min(PAGE));
    let past = catalog_for("   ", first.total).await.unwrap();
    assert!(past.apps.is_empty());
    assert_eq!(past.total, first.total);
    let (local, total) = catalog::page("zzzz-no-such-maker", 0, PAGE);
    assert!(local.is_empty() && total == 0);
    let later = catalog_for("zzzz-no-such-maker", 5).await.unwrap();
    assert!(later.apps.is_empty() && later.total == 0);
}

#[tokio::test]
async fn a_long_search_is_refused() {
    let refused = catalog_for(&"a".repeat(101), 0).await.err().unwrap();
    assert_eq!(refused.code, "invalid_request");
    assert_eq!(refused.message, "That search is too long.");
}

#[tokio::test]
async fn a_logo_comes_only_from_a_secure_address() {
    let cache = tempfile::tempdir().unwrap();
    for url in [
        "http://maker.example/logo.png".to_owned(),
        format!("https://{}", "a".repeat(2050)),
    ] {
        let refused = icon_in(cache.path(), url).await.unwrap_err();
        assert_eq!(refused.code, "invalid_request");
    }
    assert!(!cache.path().join("app-logos").exists());
}

#[tokio::test]
async fn a_saved_logo_is_served_from_the_cache() {
    let cache = tempfile::tempdir().unwrap();
    let url = "https://maker.example/logo.png".to_owned();
    let folder = cache.path().join("app-logos");
    std::fs::create_dir_all(&folder).unwrap();
    let name = format!("{:x}", sha2::Sha256::digest(url.as_bytes()));
    std::fs::write(folder.join(&name), "data:image/png;base64,AAAA").unwrap();
    assert_eq!(
        icon_in(cache.path(), url).await.unwrap(),
        "data:image/png;base64,AAAA"
    );
}

#[tokio::test]
async fn a_recent_miss_is_not_fetched_again() {
    let cache = tempfile::tempdir().unwrap();
    let url = "https://maker.example/missing.png".to_owned();
    let folder = cache.path().join("app-logos");
    std::fs::create_dir_all(&folder).unwrap();
    let name = format!("{:x}", sha2::Sha256::digest(url.as_bytes()));
    std::fs::write(folder.join(&name), "").unwrap();
    let refused = icon_in(cache.path(), url).await.unwrap_err();
    assert_eq!(refused.message, "That logo can't be shown.");
}
