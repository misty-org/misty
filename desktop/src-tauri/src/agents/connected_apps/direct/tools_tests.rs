use serde_json::json;

use super::*;

#[test]
fn every_character_outside_letters_and_digits_becomes_an_underscore() {
    assert_eq!(upper("notion-search v2.1"), "NOTION_SEARCH_V2_1");
    assert_eq!(upper("ünï"), "_N_");
    assert_eq!(upper(""), "");
}

#[test]
fn a_tool_without_a_name_is_left_out() {
    assert!(tool_of(&json!({ "title": "Nameless" })).is_none());
    assert!(tool_of(&json!({ "name": 7 })).is_none());
}

#[test]
fn hints_are_read_only_when_exactly_true() {
    let tool = tool_of(
        &json!({ "name": "wipe", "annotations": { "destructiveHint": true, "readOnlyHint": "yes" } }),
    )
    .unwrap();
    assert!(tool.destructive);
    assert!(!tool.read_only);
}

#[test]
fn a_tool_keeps_who_may_see_it() {
    let tool =
        tool_of(&json!({ "name": "chart", "_meta": { "ui": { "visibility": ["app"] } } })).unwrap();
    assert!(tool.for_app);
}

#[test]
fn forgetting_tools_of_an_unknown_connection_is_harmless() {
    forget_tools("never-cached");
    assert!(tool_cache().lock().unwrap().get("never-cached").is_none());
}
