use serde_json::json;

use super::super::store::Connection;
use super::*;

fn connection(app: &str) -> Connection {
    Connection {
        id: format!("{app}-1"),
        app: app.to_owned(),
        name: format!("{app} work"),
        ..Connection::default()
    }
}

fn tool(name: &str, title: &str, description: &str) -> DirectTool {
    tool_of(
        "app",
        &json!({ "name": name, "title": title, "description": description }),
    )
    .unwrap()
}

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
fn the_title_falls_back_to_the_annotation_then_the_name() {
    let titled = tool_of("app", &json!({ "name": "a", "title": "Top" })).unwrap();
    assert_eq!(titled.title, "Top");
    let annotated = tool_of(
        "app",
        &json!({ "name": "a", "annotations": { "title": "Note" } }),
    )
    .unwrap();
    assert_eq!(annotated.title, "Note");
    let bare = tool_of("app", &json!({ "name": "list_things" })).unwrap();
    assert_eq!(bare.title, "list_things");
    assert_eq!(bare.description, "");
    assert!(bare.input_schema.is_null());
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
fn connections_show_as_active_accounts() {
    let list = active(&[connection("linear"), connection("notion")]);
    assert_eq!(list.len(), 2);
    assert_eq!(
        list[0],
        ActiveAccount {
            app: "linear".to_owned(),
            account: "linear-1".to_owned(),
            alias: "linear work".to_owned(),
            status: "active".to_owned(),
        }
    );
}

#[test]
fn search_words_are_lowercase_and_longer_than_two_letters() {
    assert_eq!(
        words("Find my GitHub PRs, in-the repo!"),
        vec!["find", "github", "prs", "the", "repo"]
    );
    assert!(words("a b to").is_empty());
}

#[test]
fn a_name_match_outweighs_a_description_match() {
    let item = connection("linear");
    let named = tool("list_issues", "List issues", "Shows work");
    let described = tool("query", "Query", "Returns the team's issues");
    let query = words("issues");
    assert_eq!(score(&query, &item, &named), 3);
    assert_eq!(score(&query, &item, &described), 1);
    assert_eq!(score(&words("calendar"), &item, &named), 0);
    assert_eq!(score(&words("linear issues"), &item, &named), 6);
}

#[test]
fn an_error_result_is_rejected_with_its_text() {
    let failed = shaped(
        "MCP_A_B",
        &json!({ "isError": true, "content": [{ "type": "text", "text": "No access" }] }),
    )
    .unwrap_err();
    assert_eq!(failed.code, "apps_rejected");
    assert_eq!(failed.message, "No access");
    let silent = shaped("MCP_A_B", &json!({ "isError": true, "content": [] })).unwrap_err();
    assert_eq!(silent.message, "The app reported that this failed.");
}

#[test]
fn structured_content_wins_over_text() {
    let result = shaped(
        "MCP_A_B",
        &json!({ "structuredContent": { "n": 1 }, "content": [{ "text": "one" }] }),
    )
    .unwrap();
    assert_eq!(result, json!({ "tool": "MCP_A_B", "data": { "n": 1 } }));
    let text = shaped(
        "MCP_A_B",
        &json!({ "structuredContent": null, "content": [{ "text": "one" }, { "image": "x" }, { "text": "two" }] }),
    )
    .unwrap();
    assert_eq!(text["data"], "one\ntwo");
}

#[test]
fn a_large_result_is_cut_to_a_preview() {
    let big = "y".repeat(RESULT_LIMIT + 10);
    let result = shaped("MCP_A_B", &json!({ "content": [{ "text": big }] })).unwrap();
    assert!(result.get("data").is_none());
    assert!(result["note"].as_str().unwrap().contains("Narrow"));
    assert!(result["data_preview"].as_str().unwrap().chars().count() <= RESULT_LIMIT);
}

#[test]
fn forgetting_tools_of_an_unknown_connection_is_harmless() {
    forget_tools("never-cached");
    assert!(tool_cache().lock().unwrap().get("never-cached").is_none());
}
