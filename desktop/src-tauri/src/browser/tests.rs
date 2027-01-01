use super::*;

#[test]
fn browser_labels_reject_unsafe_identifiers() {
    assert!(webview_label("tab-123").is_ok());
    assert!(webview_label("../main").is_err());
    assert!(webview_label("").is_err());
}

#[test]
fn browser_navigation_accepts_only_web_urls() {
    assert!(external_url("about:blank").is_ok());
    assert!(external_url("https://example.com").is_ok());
    assert!(external_url("javascript:alert(1)").is_err());
    assert!(external_url("file:///tmp/private").is_err());
    assert!(external_url("https://tenant.identity.example/login").is_ok());
    assert!(external_url("https://user:password@example.com").is_err());
    assert!(external_url("misty-extension://localhost/app.js").is_err());
}

#[test]
fn browser_bounds_do_not_require_creation_fields() {
    let request: BrowserWebviewBoundsRequest = serde_json::from_value(json!({
        "id": "tab-123",
        "x": 10.0,
        "y": 20.0,
        "width": 800.0,
        "height": 600.0
    }))
    .unwrap();
    assert_eq!(request.id, "tab-123");
    let (_, size) = logical_bounds(request.x, request.y, request.width, request.height);
    assert_eq!(size.width, 800.0);
    assert_eq!(size.height, 600.0);
}
