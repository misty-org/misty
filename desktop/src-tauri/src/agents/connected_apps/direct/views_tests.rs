use base64::Engine;
use serde_json::json;

use super::super::store::Connection;
use super::super::tools::tool_of;
use super::*;

#[test]
fn a_view_is_read_from_either_meta_key_and_must_be_a_ui_address() {
    assert_eq!(
        resource_of(&json!({ "_meta": { "ui": { "resourceUri": "ui://a" } } })).as_deref(),
        Some("ui://a")
    );
    assert_eq!(
        resource_of(&json!({ "_meta": { "ui/resourceUri": "ui://b" } })).as_deref(),
        Some("ui://b")
    );
    assert!(resource_of(&json!({ "_meta": { "ui": { "resourceUri": "https://x" } } })).is_none());
    assert!(resource_of(&json!({})).is_none());
}

#[test]
fn a_tool_without_a_visibility_list_is_seen_by_everyone() {
    assert!(visible_to(&json!({}), "model"));
    let only_app = json!({ "_meta": { "ui": { "visibility": ["app"] } } });
    assert!(visible_to(&only_app, "app"));
    assert!(!visible_to(&only_app, "model"));
    assert!(!visible_to(
        &json!({ "_meta": { "ui": { "visibility": [] } } }),
        "app"
    ));
}

#[test]
fn arguments_in_any_key_order_share_one_key() {
    let a = json!({ "b": 1, "a": { "z": [ { "y": 1, "x": 2 } ], "c": null } });
    let b = json!({ "a": { "c": null, "z": [ { "x": 2, "y": 1 } ] }, "b": 1 });
    assert_eq!(result_key("c", "t", &a), result_key("c", "t", &b));
    assert_ne!(result_key("c", "t", &a), result_key("c", "u", &a));
    assert_eq!(canonical(&json!([3, "x"])), json!([3, "x"]));
}

#[test]
fn a_remembered_result_is_found_again_and_replaced_by_a_newer_one() {
    let args = json!({ "q": "views-test-1" });
    remember("views-conn", "search", &args, &json!({ "n": 1 }));
    remember("views-conn", "search", &args, &json!({ "n": 2 }));
    assert_eq!(
        recall("views-conn", "search", &args),
        Some(json!({ "n": 2 }))
    );
    let held = results().lock().unwrap();
    let key = result_key("views-conn", "search", &args);
    assert_eq!(held.iter().filter(|(seen, _)| seen == &key).count(), 1);
    drop(held);
    let args = json!({ "q": "views-test-big" });
    remember(
        "views-conn",
        "big",
        &args,
        &json!("z".repeat(RESULT_LIMIT + 1)),
    );
    assert!(recall("views-conn", "big", &args).is_none());
    for n in 0..RESULTS_KEPT + 5 {
        remember("views-cap", "t", &json!({ "n": n }), &json!(n));
    }
    assert!(results().lock().unwrap().len() <= RESULTS_KEPT);
    assert!(recall("views-cap", "t", &json!({ "n": 0 })).is_none());
    assert_eq!(
        recall("views-cap", "t", &json!({ "n": RESULTS_KEPT + 4 })),
        Some(json!(RESULTS_KEPT + 4))
    );
}

#[test]
fn the_mime_type_matches_without_spaces_or_case() {
    assert!(same_mime("text/html;profile=mcp-app"));
    assert!(same_mime("TEXT/HTML; profile=MCP-APP"));
    assert!(!same_mime("text/html"));
}

fn content(uri: &str, mime: &str) -> serde_json::Value {
    json!({ "uri": uri, "mimeType": mime, "text": format!("<p>{uri}</p>"), "_meta": { "ui": { "csp": { "a": 1 } } } })
}

#[test]
fn the_view_with_the_asked_address_is_picked_else_the_first() {
    let read =
        json!({ "contents": [content("ui://one", MIME_TYPE), content("ui://two", MIME_TYPE)] });
    let two = resource_in("ui://two", &read).unwrap();
    assert_eq!(two.html, "<p>ui://two</p>");
    assert_eq!(two.meta, json!({ "csp": { "a": 1 } }));
    assert_eq!(
        resource_in("ui://other", &read).unwrap().html,
        "<p>ui://one</p>"
    );
}

#[test]
fn a_view_that_cannot_be_shown_is_refused() {
    let refused = |read: serde_json::Value| resource_in("ui://a", &read).err().unwrap().message;
    assert_eq!(refused(json!({})), "The app sent no view.");
    assert_eq!(
        refused(json!({ "contents": [content("ui://a", "text/html")] })),
        "The app's view isn't one Misty can show."
    );
    assert_eq!(
        refused(json!({ "contents": [{ "uri": "ui://a", "mimeType": MIME_TYPE }] })),
        "The app's view is empty."
    );
    assert_eq!(
        refused(json!({ "contents": [{ "uri": "ui://a", "mimeType": MIME_TYPE, "blob": "%%%" }] })),
        "The app's view couldn't be read."
    );
    assert_eq!(
        refused(
            json!({ "contents": [{ "uri": "ui://a", "mimeType": MIME_TYPE, "text": "x".repeat(HTML_LIMIT + 1) }] })
        ),
        "The app's view is too large to show."
    );
    assert_eq!(
        resource_in("ui://a", &json!({})).err().unwrap().code,
        "apps_view_unreadable"
    );
}

#[test]
fn a_view_may_come_as_base64() {
    let blob = base64::engine::general_purpose::STANDARD.encode("<b>hi</b>");
    let read = json!({ "contents": [{ "uri": "ui://a", "mimeType": MIME_TYPE, "blob": blob }] });
    let found = resource_in("ui://a", &read).unwrap();
    assert_eq!(found.html, "<b>hi</b>");
    assert!(found.meta.is_null());
}

#[test]
fn a_tool_is_classified_by_its_hints_and_name() {
    let connection = Connection {
        app: "gmail".to_owned(),
        ..Connection::default()
    };
    let of = |tool: serde_json::Value| kind_of(&connection, &tool_of("gmail", &tool).unwrap());
    assert_eq!(of(json!({ "name": "send_email" })), Kind::Consequential);
    assert_eq!(of(json!({ "name": "delete_thread" })), Kind::Destructive);
    assert_eq!(
        of(json!({ "name": "send_email", "annotations": { "readOnlyHint": true } })),
        Kind::Read
    );
    assert_eq!(
        of(json!({ "name": "list_labels", "annotations": { "destructiveHint": true } })),
        Kind::Destructive
    );
    assert_eq!(of(json!({ "name": "rename_label" })), Kind::Write);
}
