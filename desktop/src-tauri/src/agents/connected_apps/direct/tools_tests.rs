use serde_json::json;

use super::*;

#[test]
fn every_character_outside_letters_and_digits_becomes_an_underscore() {
    assert_eq!(upper("notion-search v2.1"), "NOTION_SEARCH_V2_1");
    assert_eq!(upper("ünï"), "_N_");
    assert_eq!(upper(""), "");
}

#[test]
fn a_long_slug_is_cut_to_128_characters() {
    let slug = slug_of("app", &"x".repeat(400));
    assert_eq!(slug.len(), 128);
    assert!(slug.starts_with("MCP_APP_XXX"));
}

#[test]
fn a_tool_without_a_name_is_left_out() {
    assert!(tool_of("app", &json!({ "title": "Nameless" })).is_none());
    assert!(tool_of("app", &json!({ "name": 7 })).is_none());
}

#[test]
fn hints_are_read_only_when_exactly_true() {
    let tool = tool_of(
        "app",
        &json!({ "name": "wipe", "annotations": { "destructiveHint": true, "readOnlyHint": "yes" } }),
    )
    .unwrap();
    assert!(tool.destructive);
    assert!(!tool.read_only);
}

#[test]
fn a_tool_keeps_its_view_and_who_may_see_it() {
    let tool = tool_of(
        "app",
        &json!({ "name": "chart", "_meta": { "ui": { "resourceUri": "ui://chart", "visibility": ["app"] } } }),
    )
    .unwrap();
    assert_eq!(tool.ui.as_deref(), Some("ui://chart"));
    assert!(tool.for_app);
    assert!(!tool.for_model);
    assert_eq!(tool.definition["name"], "chart");
}

#[test]
fn forgetting_tools_of_an_unknown_connection_is_harmless() {
    forget_tools("never-cached");
    assert!(tool_cache().lock().unwrap().get("never-cached").is_none());
}
