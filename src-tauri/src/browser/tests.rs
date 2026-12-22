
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
fn browser_page_and_renderer_swap_sibling_order_for_overlays() {
    assert!(!browser_child_should_be_below_renderer(false));
    assert!(browser_child_should_be_below_renderer(true));
}

#[test]
fn managed_profile_observations_expose_only_logical_identity() {
    let session = BrowserSession {
        store_id: Some("b".repeat(64)),
        profile: Some("a".repeat(64)),
        ..Default::default()
    };
    let target =
        browser_target_observation(&session, &Url::parse("https://example.test/").unwrap());
    assert_eq!(target["profileId"], "a".repeat(64));
    assert!(!target.to_string().contains(&"b".repeat(64)));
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
    assert!(!request.native_live_resize);
    let (_, size) = logical_bounds(request.x, request.y, request.width, request.height);
    assert_eq!(size.width, 800.0);
    assert_eq!(size.height, 600.0);
}

#[test]
fn browser_capabilities_are_closed_over_known_operations() {
    assert!(is_browser_capability("browser.inspect"));
    assert!(is_browser_capability("browser.type"));
    assert!(is_browser_capability("browser.interact"));
    assert!(is_browser_capability("browser.downloads.list"));
    assert!(!is_browser_capability("browser.eval"));
}

#[test]
fn new_snapshots_invalidate_old_element_references() {
    let mut session = BrowserSession::default();
    let first = replace_snapshot_targets(
        &mut session,
        vec![RawInteractiveElement {
            target: "snapshot-a:0".to_owned(),
            tag: "button".to_owned(),
            role: String::new(),
            name: "First".to_owned(),
        }],
    );
    let first_ref = first[0]["ref"].as_str().unwrap().to_owned();
    let second = replace_snapshot_targets(
        &mut session,
        vec![RawInteractiveElement {
            target: "snapshot-b:0".to_owned(),
            tag: "a".to_owned(),
            role: String::new(),
            name: "Second".to_owned(),
        }],
    );
    assert!(!session.element_targets.contains_key(&first_ref));
    assert_ne!(first[0]["ref"], second[0]["ref"]);
}

#[test]
fn grants_are_agent_capability_and_expiry_scoped() {
    let mut session = BrowserSession::default();
    session.grants.insert(
        "grant".to_owned(),
        BrowserGrant {
            agent_id: "agent-a".to_owned(),
            capabilities: HashSet::from(["browser.inspect".to_owned()]),
            expires_at: Utc::now() + chrono::Duration::minutes(5),
        },
    );
    let mut request = BrowserAgentExecuteRequest {
        scope_id: "scope".to_owned(),
        grant_id: "grant".to_owned(),
        agent_id: "agent-a".to_owned(),
        operation: "browser.inspect".to_owned(),
        input: Value::Null,
        policy_call: None,
        policy: PagePolicy::default(),
    };
    assert!(validate_browser_grant(&mut session, &request).is_ok());
    request.agent_id = "agent-b".to_owned();
    assert!(validate_browser_grant(&mut session, &request).is_err());
    request.agent_id = "agent-a".to_owned();
    request.operation = "browser.click".to_owned();
    assert!(validate_browser_grant(&mut session, &request).is_err());
    session.grants.get_mut("grant").unwrap().expires_at = Utc::now();
    request.operation = "browser.inspect".to_owned();
    assert!(validate_browser_grant(&mut session, &request).is_err());
}
