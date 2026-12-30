use serde_json::json;

use super::super::store::Connection;
use super::super::tools::tool_of;
use super::*;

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
fn a_tool_is_classified_by_its_hints_and_name() {
    let connection = Connection {
        app: "gmail".to_owned(),
        ..Connection::default()
    };
    let of = |tool: serde_json::Value| kind_of(&connection, &tool_of(&tool).unwrap());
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
