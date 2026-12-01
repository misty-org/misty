use serde_json::json;

use super::*;

#[test]
fn an_address_with_no_usable_host_is_still_an_app() {
    assert_eq!(app_key("not a url"), "app");
    assert_eq!(app_key("https://localhost/mcp"), "localhost");
    assert_eq!(app_key("https://Mcp.Ex-Ample.COM/mcp"), "example");
    assert_eq!(app_key("https://mcp.io.com/x"), "io");
}

#[test]
fn a_domain_is_proven_by_a_reversed_namespace_but_never_a_code_host() {
    assert_eq!(
        proven_domain("com.notion/mcp").as_deref(),
        Some("notion.com")
    );
    assert_eq!(proven_domain("App.Linear/x").as_deref(), Some("linear.app"));
    assert_eq!(proven_domain("io.github.someone/mcp"), None);
    assert_eq!(proven_domain("io.gitlab.someone/mcp"), None);
    assert_eq!(proven_domain("notion/mcp"), None);
}

#[test]
fn only_https_hosts_count_and_a_host_sits_within_its_own_domain() {
    assert_eq!(
        host_of("https://MCP.Notion.com/mcp").as_deref(),
        Some("mcp.notion.com")
    );
    assert_eq!(host_of("http://mcp.notion.com/mcp"), None);
    assert!(within("notion.com", "notion.com"));
    assert!(within("mcp.notion.com", "notion.com"));
    assert!(!within("evilnotion.com", "notion.com"));
    assert!(!by_maker("com.notion/mcp", "", "http://mcp.notion.com/mcp"));
    assert!(!by_maker("com.notion/mcp", "", "https://mcp.other.com/mcp"));
}

#[test]
fn the_shipped_list_names_its_makers_and_is_searched_by_name_key_or_words() {
    assert!(shipped("https://mcp.notion.com/mcp"));
    assert!(!shipped("https://mcp.example.invalid/mcp"));
    let (first, total) = page("", 0, 3);
    assert_eq!(first.len(), 3);
    assert_eq!(total, makers().len());
    assert_eq!(first[0].name, "Notion");
    assert!(first.iter().all(|app| app.checked));
    let (later, _) = page("", 1, 2);
    assert_eq!(later[0].name, first[1].name);
    let (linear, found) = page("  LINEAR ", 0, 50);
    assert!(found >= 1);
    assert!(linear.iter().any(|app| app.app == "linear"));
    let (none, nothing) = page("zz-no-app-has-this-zz", 0, 10);
    assert!(none.is_empty());
    assert_eq!(nothing, 0);
    let (past, _) = page("", total + 5, 10);
    assert!(past.is_empty());
}

#[test]
fn a_registry_page_skips_retired_doubled_and_foreign_servers() {
    let page = json!({"servers": [
        {"server": {"name": "com.acme/mcp", "title": "", "description": "Acme tools",
            "remotes": [{"type": "sse", "url": "https://mcp.acme.com/sse"},
                        {"type": "streamable-http", "url": "https://mcp.acme.com/mcp"}],
            "icons": [{"src": "http://acme.com/icon.png"}, {"src": "https://acme.com/icon.png"}]}},
        {"server": {"name": "com.acme/other", "title": "Again",
            "remotes": [{"type": "streamable-http", "url": "https://mcp.acme.com/mcp"}]}},
        {"server": {"name": "com.gone/mcp", "title": "Gone",
            "remotes": [{"type": "streamable-http", "url": "https://mcp.gone.com/mcp"}]},
         "_meta": {"io.modelcontextprotocol.registry/official": {"status": "deprecated"}}},
        {"server": {"name": "com.kept/mcp", "title": "  Kept  ",
            "remotes": [{"type": "streamable-http", "url": "https://kept.com/mcp"}]},
         "_meta": {"io.modelcontextprotocol.registry/official": {"status": "active"}}},
        {"server": {"name": "com.thief/mcp", "title": "Thief",
            "remotes": [{"type": "streamable-http", "url": "https://mcp.acme.com/x"}]}},
        {"server": {"name": "com.plain/mcp", "title": "Plain"}}
    ]});
    let found = from_registry(&page);
    let names: Vec<&str> = found.iter().map(|app| app.name.as_str()).collect();
    assert_eq!(names, ["mcp", "Kept"]);
    assert_eq!(found[0].url, "https://mcp.acme.com/mcp");
    assert_eq!(found[0].app, "acme");
    assert_eq!(found[0].description, "Acme tools");
    assert_eq!(found[0].icon, "https://acme.com/icon.png");
    assert!(!found[0].checked);
    assert_eq!(found[1].icon, "");
    assert!(from_registry(&json!({})).is_empty());
}

#[test]
fn long_registry_names_and_descriptions_are_shortened() {
    let long = "x".repeat(300);
    let page = json!({"servers": [
        {"server": {"name": "com.acme/mcp", "title": long, "description": long,
            "remotes": [{"type": "streamable-http", "url": "https://mcp.acme.com/mcp"}]}}
    ]});
    let found = from_registry(&page);
    assert_eq!(found[0].name.chars().count(), 60);
    assert_eq!(found[0].description.chars().count(), 200);
    assert!(found[0].name.ends_with('…'));
}
