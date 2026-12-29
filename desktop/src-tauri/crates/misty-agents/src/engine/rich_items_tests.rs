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
    let items = extract_from_assistant_text(text, "claude");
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
    let items = extract_from_assistant_text(text, "codex");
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
fn extracts_citations_in_tag_and_bracket_forms() {
    let text = concat!(
        "According to the spec:\n",
        "<cite source=\"rfc-9110\" location=\"Section 9.1\">GET is safe and idempotent.</cite>\n",
        "[cite:design-doc] \"Zero-downtime deploys require dual writes.\" (p. 14)\n"
    );
    let items = extract_from_assistant_text(text, "acp");
    assert_eq!(
        items,
        vec![
            ItemBody::Citation {
                source_id: "rfc-9110".to_owned(),
                quote: "GET is safe and idempotent.".to_owned(),
                location: Some("Section 9.1".to_owned()),
            },
            ItemBody::Citation {
                source_id: "design-doc".to_owned(),
                quote: "Zero-downtime deploys require dual writes.".to_owned(),
                location: Some("p. 14".to_owned()),
            },
        ]
    );
}

#[test]
fn extracts_handoffs_in_comment_and_bracket_forms() {
    let text = concat!(
        "<!-- handoff: claude -> codex (tokens=4800) --> Implement the Rust backend changes\n",
        "[handoff to=acp tokens=1200] Run verification suite\n"
    );
    let items = extract_from_assistant_text(text, "claude");
    assert_eq!(
        items,
        vec![
            ItemBody::Handoff {
                from_engine: "claude".to_owned(),
                to_engine: "codex".to_owned(),
                summary: "Implement the Rust backend changes".to_owned(),
                context_tokens: Some(4800),
            },
            ItemBody::Handoff {
                from_engine: "claude".to_owned(),
                to_engine: "acp".to_owned(),
                summary: "Run verification suite".to_owned(),
                context_tokens: Some(1200),
            },
        ]
    );
}

#[test]
fn emit_rich_items_serializes_all_five_variants_matching_frontend_schema() {
    let mut store = ItemStore::new(ThreadId::from("thr_1"), TurnId::from("trn_1"));

    // 1. Assistant message triggering HtmlRender, SecretCard, Citation, Handoff
    let assistant_text = concat!(
        "```html title=\"Preview\" height=240\n<p>Hi</p>\n```\n",
        "Secret: op://Work/GitHub/token\n",
        "<cite source=\"doc-1\" location=\"L10\">Exact quote</cite>\n",
        "<!-- handoff: claude -> codex (tokens=900) --> Finish tests\n"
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
    let out1 = emit_rich_items(&mut store, &msg_id, 100, "claude");

    // Re-emitting is idempotent
    let duplicate = emit_rich_items(&mut store, &msg_id, 101, "claude");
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
    let out2 = emit_rich_items(&mut store, &tool_id, 200, "claude");

    let mut all_bodies = upserted_bodies(&out1);
    all_bodies.extend(upserted_bodies(&out2));
    assert_eq!(all_bodies.len(), 5);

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

    assert_eq!(serialized[2]["type"], "citation");
    assert_eq!(serialized[2]["sourceId"], "doc-1");
    assert_eq!(serialized[2]["quote"], "Exact quote");
    assert_eq!(serialized[2]["location"], "L10");

    assert_eq!(serialized[3]["type"], "handoff");
    assert_eq!(serialized[3]["fromEngine"], "claude");
    assert_eq!(serialized[3]["toEngine"], "codex");
    assert_eq!(serialized[3]["summary"], "Finish tests");
    assert_eq!(serialized[3]["contextTokens"], 900);

    assert_eq!(serialized[4]["type"], "mcp_app");
    assert_eq!(serialized[4]["server"], "figma");
    assert_eq!(serialized[4]["appUri"], "ui://figma/frame");
    assert_eq!(serialized[4]["toolName"], "render_widget");
    assert_eq!(serialized[4]["state"], json!({ "nodeId": "1:2" }));
}
