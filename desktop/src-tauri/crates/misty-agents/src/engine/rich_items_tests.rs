use serde_json::{json, Value};

use crate::engine::ids::{ThreadId, TurnId};
use crate::engine::item_store::ItemStore;
use crate::engine::items::{ItemBody, ItemStatus};
use crate::engine::output::EngineOutput;
use crate::engine::rich_items::{emit_rich_items, extract_from_assistant_text, extract_from_tool};

fn upserted_bodies(outputs: &[EngineOutput]) -> Vec<&ItemBody> {
    outputs
        .iter()
        .filter_map(|o| match o {
            EngineOutput::ItemUpserted(item) if item.status == ItemStatus::Completed => {
                Some(&item.body)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn extracts_html_and_svg_renders_with_attrs() {
    let text = concat!(
        "Here is a chart:\n",
        "```html title=\"Revenue Chart\" height=320\n",
        "<div class=\"chart\">$42k</div>\n",
        "```\n",
        "And an icon:\n",
        "```svg\n",
        "<svg width=\"16\" height=\"16\"><circle cx=\"8\" cy=\"8\" r=\"6\"/></svg>\n",
        "```\n"
    );
    let items = extract_from_assistant_text(text);
    assert_eq!(items.len(), 2);
    assert_eq!(
        items[0],
        ItemBody::HtmlRender {
            html: "<div class=\"chart\">$42k</div>".to_owned(),
            title: Some("Revenue Chart".to_owned()),
            height: Some(320),
        }
    );
    assert_eq!(
        items[1],
        ItemBody::HtmlRender {
            html: "<svg width=\"16\" height=\"16\"><circle cx=\"8\" cy=\"8\" r=\"6\"/></svg>"
                .to_owned(),
            title: None,
            height: None,
        }
    );
}

#[test]
fn extracts_mcp_app_from_meta_ui_and_ui_resource() {
    let meta_output = json!({
        "_meta": {
            "ui": {
                "resourceUri": "ui://linear/issue-board",
                "state": { "projectId": "ENG" }
            }
        },
        "content": [{ "type": "text", "text": "Opened board" }]
    });
    let from_meta = extract_from_tool(Some("linear"), "open_board", &meta_output);
    assert_eq!(
        from_meta,
        vec![ItemBody::McpApp {
            server: "linear".to_owned(),
            app_uri: "ui://linear/issue-board".to_owned(),
            tool_name: "open_board".to_owned(),
            state: json!({ "projectId": "ENG" }),
        }]
    );

    let resource_output = json!({
        "content": [
            {
                "type": "resource",
                "resource": {
                    "uri": "ui://stripe/dashboard",
                    "text": "{\"account\":\"acct_123\"}"
                }
            }
        ]
    });
    let from_resource = extract_from_tool(Some("stripe"), "view_dashboard", &resource_output);
    assert_eq!(
        from_resource,
        vec![ItemBody::McpApp {
            server: "stripe".to_owned(),
            app_uri: "ui://stripe/dashboard".to_owned(),
            tool_name: "view_dashboard".to_owned(),
            state: json!({ "account": "acct_123" }),
        }]
    );
}

#[test]
fn extracts_secret_cards_and_deduplicates() {
    let text = "Use op://Engineering/Stripe/api_key and again op://Engineering/Stripe/api_key plus vault://prod/db/password.";
    let items = extract_from_assistant_text(text);
    assert_eq!(
        items,
        vec![
            ItemBody::SecretCard {
                reference: "op://Engineering/Stripe/api_key".to_owned(),
                provider: "1password".to_owned(),
                label: "Stripe / api_key".to_owned(),
                redacted: true,
            },
            ItemBody::SecretCard {
                reference: "vault://prod/db/password".to_owned(),
                provider: "vault".to_owned(),
                label: "db / password".to_owned(),
                redacted: true,
            },
        ]
    );
}

#[test]
fn emit_rich_items_serializes_each_variant_matching_frontend_schema() {
    let mut store = ItemStore::new(ThreadId::from("thr_1"), TurnId::from("trn_1"));

    // 1. Assistant message triggering HtmlRender and SecretCard
    let assistant_text = concat!(
        "```html title=\"Preview\" height=240\n<p>Hi</p>\n```\n",
        "Secret: op://Work/GitHub/token\n",
    );
    let (msg_id, _) = store.begin(
        ItemBody::AssistantMessage {
            text: assistant_text.to_owned(),
            streaming: false,
        },
        None,
        None,
        100,
    );
    store.complete(&msg_id, ItemStatus::Completed, 100);
    let out1 = emit_rich_items(&mut store, &msg_id, 100);

    // Re-emitting is idempotent
    let duplicate = emit_rich_items(&mut store, &msg_id, 101);
    assert!(duplicate.is_empty());

    // 2. Tool item triggering McpApp
    let (tool_id, _) = store.begin(
        ItemBody::Tool {
            name: "render_widget".to_owned(),
            server: Some("figma".to_owned()),
            input: json!({}),
            output: Some(json!({
                "_meta": {
                    "ui": {
                        "resourceUri": "ui://figma/frame",
                        "state": { "nodeId": "1:2" }
                    }
                }
            })),
            pictures: Vec::new(),
        },
        None,
        None,
        200,
    );
    store.complete(&tool_id, ItemStatus::Completed, 200);
    let out2 = emit_rich_items(&mut store, &tool_id, 200);

    let mut all_bodies = upserted_bodies(&out1);
    all_bodies.extend(upserted_bodies(&out2));
    assert_eq!(all_bodies.len(), 3);

    // Verify camelCase field serialization matching turn_item_types.ts
    let serialized: Vec<Value> = all_bodies
        .iter()
        .map(|b| serde_json::to_value(b).expect("serialize item body"))
        .collect();

    assert_eq!(serialized[0]["type"], "html_render");
    assert_eq!(serialized[0]["html"], "<p>Hi</p>");
    assert_eq!(serialized[0]["title"], "Preview");
    assert_eq!(serialized[0]["height"], 240);

    assert_eq!(serialized[1]["type"], "secret_card");
    assert_eq!(serialized[1]["reference"], "op://Work/GitHub/token");
    assert_eq!(serialized[1]["provider"], "1password");
    assert_eq!(serialized[1]["label"], "GitHub / token");
    assert_eq!(serialized[1]["redacted"], true);

    assert_eq!(serialized[2]["type"], "mcp_app");
    assert_eq!(serialized[2]["server"], "figma");
    assert_eq!(serialized[2]["appUri"], "ui://figma/frame");
    assert_eq!(serialized[2]["toolName"], "render_widget");
    assert_eq!(serialized[2]["state"], json!({ "nodeId": "1:2" }));
}
