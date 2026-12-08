use serde_json::json;

use super::commands::app_key;
use super::client::answer_in;
use super::commands::test_plain_page;
use super::oauth::{challenge_of, test_callback_answer, test_callback_code};
use super::store::{unique_app, Connection};
use super::tools::{is_direct, slug_of, tool_of};

#[test]
fn apps_are_named_after_their_domain() {
    assert_eq!(app_key("https://mcp.notion.com/mcp"), "notion");
    assert_eq!(app_key("https://api.dashboard.plaid.com/mcp/"), "plaid");
    assert_eq!(app_key("https://netlify-mcp.netlify.app/mcp"), "netlify");
    assert_eq!(app_key("https://mcp.example.co.uk/mcp"), "example");
}

#[test]
fn pkce_matches_the_rfc_example() {
    assert_eq!(
        challenge_of("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

#[test]
fn the_browser_comes_back_with_a_code_for_this_sign_in() {
    assert_eq!(
        test_callback_code("GET /callback?code=abc&state=s1 HTTP/1.1", "s1"),
        Some(Ok("abc".to_owned()))
    );
    assert!(matches!(
        test_callback_code("GET /callback?code=abc&state=other HTTP/1.1", "s1"),
        Some(Err(_))
    ));
    assert!(matches!(
        test_callback_code("GET /callback?error=access_denied&state=s1 HTTP/1.1", "s1"),
        Some(Err(message)) if message.contains("cancelled")
    ));
    assert_eq!(test_callback_code("GET /favicon.ico HTTP/1.1", "s1"), None);
}

#[test]
fn a_finished_sign_in_moves_the_tab_off_the_local_address() {
    let moved = test_callback_answer(true, Some("https://example.com/connected"));
    assert!(moved.starts_with("HTTP/1.1 303 See Other\r\n"));
    assert!(moved.contains("\r\nLocation: https://example.com/connected\r\n"));
    assert!(test_callback_answer(true, None).contains("You're signed in"));
    let failed = test_callback_answer(false, Some("https://example.com/connected"));
    assert!(failed.starts_with("HTTP/1.1 200 OK") && failed.contains("didn't finish"));
}

#[test]
fn only_a_bare_web_page_ends_a_sign_in() {
    assert_eq!(
        test_plain_page("https://example.com/connected").as_deref(),
        Some("https://example.com/connected")
    );
    assert!(test_plain_page("http://localhost:5176/connected").is_some());
    assert_eq!(test_plain_page("http://example.com/connected"), None);
    assert_eq!(
        test_plain_page("https://example.com/connected?code=1"),
        None
    );
    assert_eq!(test_plain_page("https://example.com/connected#x"), None);
    assert_eq!(test_plain_page("misty://connected"), None);
    assert_eq!(test_plain_page("javascript:alert(1)"), None);
}

#[test]
fn answers_are_read_from_json_or_an_event_stream() {
    let json_body = r#"{"jsonrpc":"2.0","id":2,"result":{"ok":true}}"#;
    assert_eq!(
        answer_in(json_body, "application/json", 2).unwrap()["result"]["ok"],
        true
    );
    let stream = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\n\
                  event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"tools\":[]}}\n\n";
    assert!(answer_in(stream, "text/event-stream", 3).unwrap()["result"]["tools"].is_array());
    assert!(answer_in(stream, "text/event-stream", 4).is_none());
}

#[test]
fn tools_get_upper_snake_case_slugs() {
    assert_eq!(
        slug_of("notion", "notion-search"),
        "MCP_NOTION_NOTION_SEARCH"
    );
    assert!(is_direct("MCP_NOTION_NOTION_SEARCH"));
    assert!(!is_direct("GMAIL_SEND_EMAIL"));
    let tool = tool_of(
        "linear",
        &json!({ "name": "list_issues", "description": "Lists issues",
            "inputSchema": { "type": "object" }, "annotations": { "readOnlyHint": true } }),
    )
    .unwrap();
    assert_eq!(tool.slug, "MCP_LINEAR_LIST_ISSUES");
    assert!(tool.read_only && !tool.destructive);
}

#[test]
fn two_servers_of_one_app_get_their_own_names() {
    let existing = vec![Connection {
        app: "cloudflare".to_owned(),
        url: "https://bindings.mcp.cloudflare.com/mcp".to_owned(),
        ..Connection::default()
    }];
    assert_eq!(
        unique_app(
            &existing,
            "cloudflare",
            "https://docs.mcp.cloudflare.com/mcp"
        ),
        "cloudflare2"
    );
    assert_eq!(
        unique_app(
            &existing,
            "cloudflare",
            "https://bindings.mcp.cloudflare.com/mcp"
        ),
        "cloudflare"
    );
}

#[tokio::test]
#[ignore]
async fn live_makers_take_a_keyless_sign_in() {
    let http = crate::engine_config::support::http_client().unwrap();
    for url in [
        "https://mcp.linear.app/mcp",
        "https://mcp.notion.com/mcp",
        "https://mcp.stripe.com",
    ] {
        let access = super::oauth::discover(&http, url).await;
        println!("{url} -> {}", access.code());
        assert_eq!(access.code(), "keyless", "{url}");
    }
    let github = super::oauth::discover(&http, "https://api.githubcopilot.com/mcp/").await;
    println!("github -> {}", github.code());
    assert_eq!(github.code(), "needs_app");
}
