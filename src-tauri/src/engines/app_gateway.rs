use std::time::Duration;

use serde_json::{json, Value};
use tauri::AppHandle;

use super::mcp::{result_content, tool_error};
use crate::agents::run_control::local_tools::{
    AppToolHost, LocalToolCall, LocalToolHost, LocalToolOutcome,
};

pub const APPS_LIST: &str = "apps_list";
pub const APP_TOOLS: &str = "app_tools";
pub const APP_CALL: &str = "app_call";

const OPEN_LIMIT: Duration = Duration::from_secs(45);
const MAX_PROBLEMS: usize = 8;

pub fn is_gateway(name: &str) -> bool {
    name == APPS_LIST || name == APP_TOOLS || name == APP_CALL
}

pub fn tools() -> Vec<Value> {
    vec![
        json!({
            "name": APPS_LIST,
            "description": "List the apps installed on this device that agents can use, apps open now or in this Space first, each with what it is for and the category of document it works on (text, canvas, scene, image, timeline, pages, table, or tools for an app with no shared document). Find the app for the job here, then list its tools with app_tools.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "search": { "type": "string", "description": "Words to look for in the apps' names and what they are for." }
                },
                "additionalProperties": false
            },
            "outputSchema": {
                "type": "object",
                "properties": {
                    "apps": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "name": { "type": "string" },
                                "description": { "type": "string" },
                                "open": { "type": "boolean" },
                                "in_space": { "type": "boolean" },
                                "category": { "type": "string" }
                            },
                            "required": ["id", "name", "description", "open", "in_space"]
                        }
                    }
                },
                "required": ["apps"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": APP_TOOLS,
            "description": "List one app's own tools, with their input schemas and a short brief on the app; call one with app_call. Apps of one category name their document tools alike, the category then a verb (canvas_read, canvas_add, canvas_change, canvas_remove, canvas_undo), so what is learned on one canvas app carries to the next; read the document with the category's _read tool first. Its page's scopeId comes with them, for reading and acting on the app's page itself with the browser tools when its tools don't cover a step. If the app isn't open, Misty opens it in its own tab first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "app": { "type": "string", "description": "The app's id from apps_list." }
                },
                "required": ["app"],
                "additionalProperties": false
            },
            "outputSchema": {
                "type": "object",
                "properties": {
                    "app": { "type": "string" },
                    "category": { "type": "string" },
                    "brief": { "type": "string" },
                    "tools": { "type": "array", "items": { "type": "object" } },
                    "page": {
                        "type": "object",
                        "properties": {
                            "scopeId": { "type": "string" },
                            "use": { "type": "string" }
                        }
                    }
                },
                "required": ["app", "tools"]
            },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": APP_CALL,
            "description": "Call one of an app's tools, with input matching its input schema from app_tools. If the app isn't open, Misty opens it in its own tab first; the person can watch the work there.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "app": { "type": "string", "description": "The app's id from apps_list." },
                    "tool": { "type": "string", "description": "The tool's name from app_tools." },
                    "input": { "type": "object", "description": "The tool's input, matching its input schema." }
                },
                "required": ["app", "tool"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": false }
        }),
    ]
}

fn structured(value: Value) -> Value {
    let pictured = value["image"]["dataUrl"].is_string() || value["displayCaptures"].is_array();
    if !pictured {
        return json!({
            "content": [{ "type": "text", "text": value.to_string() }],
            "structuredContent": value,
        });
    }
    let mut result = result_content(value);
    let plain = result["content"][0]["text"]
        .as_str()
        .and_then(|text| serde_json::from_str::<Value>(text).ok());
    if let Some(plain) = plain {
        result["structuredContent"] = plain;
    }
    result
}

fn rejected(code: &str, message: &str) -> Value {
    tool_error(format!("{message} ({code})"))
}

async fn open(
    app: &AppHandle,
    run_id: &str,
    call_id: &str,
    app_id: &str,
    space: Option<&str>,
) -> Result<Vec<Value>, String> {
    if app_id == "misty" {
        let sdk = super::domain_router::Catalog::for_run(app, run_id)
            .await
            .sdk;
        return (!sdk.is_empty())
            .then_some(sdk)
            .ok_or_else(|| "Misty SDK tools are unavailable in this run's window.".to_owned());
    }
    if let Some(tools) = crate::apps::mcp::live_tools(app_id, space) {
        return Ok(tools);
    }
    let Some(opener) = crate::apps::mcp::opener(app_id, space) else {
        return Err(if crate::apps::mcp::knows(app_id) {
            format!("{app_id} can't be opened in this agent's Space. Ask the person to open it.")
        } else {
            format!("There is no app called {app_id}. apps_list shows the installed apps.")
        });
    };
    let mut changes = crate::apps::mcp::changes();
    let host = AppToolHost { app: app.clone() };
    let outcome = host
        .call(LocalToolCall {
            run_id: run_id.to_owned(),
            call_id: format!("{call_id}-open"),
            turn: 0,
            name: opener,
            input: json!({}),
        })
        .await;
    if let LocalToolOutcome::Rejected { message, .. } = outcome {
        return Err(message);
    }
    let waited = tokio::time::timeout(OPEN_LIMIT, async {
        loop {
            if let Some(tools) = crate::apps::mcp::live_tools(app_id, space) {
                return Some(tools);
            }
            if changes.changed().await.is_err() {
                return None;
            }
        }
    })
    .await;
    match waited {
        Ok(Some(tools)) => Ok(tools),
        _ => Err(format!(
            "{app_id} opened but didn't offer its tools in time. Try app_tools again in a moment."
        )),
    }
}

pub async fn call(
    app: &AppHandle,
    run_id: &str,
    call_id: String,
    name: &str,
    arguments: &Value,
) -> Value {
    let space = crate::agents::run_control::local_tools::space_of_run(app, run_id).await;
    let space = space.as_deref();
    match name {
        APPS_LIST => structured(json!({
            "apps": crate::apps::mcp::listing(space, arguments["search"].as_str()),
        })),
        APP_TOOLS => {
            let Some(app_id) = arguments["app"].as_str().filter(|id| !id.is_empty()) else {
                return tool_error("Give the app's id from apps_list.".into());
            };
            match open(app, run_id, &call_id, app_id, space).await {
                Err(message) => tool_error(message),
                Ok(tools) => {
                    let mut listed = json!({ "app": app_id, "tools": tools });
                    if let Some(brief) = crate::apps::mcp::brief(app_id) {
                        listed["brief"] = json!(brief);
                    }
                    if let Some(category) = crate::apps::mcp::category(app_id) {
                        listed["category"] = json!(category);
                    }
                    structured(listed)
                }
            }
        }
        APP_CALL => {
            let (Some(app_id), Some(tool)) = (
                arguments["app"].as_str().filter(|id| !id.is_empty()),
                arguments["tool"].as_str().filter(|tool| !tool.is_empty()),
            ) else {
                return tool_error(
                    "Give the app's id from apps_list and a tool's name from app_tools.".into(),
                );
            };
            let tools = match open(app, run_id, &call_id, app_id, space).await {
                Ok(tools) => tools,
                Err(message) => return tool_error(message),
            };
            let target = if app_id == "misty" {
                tools.iter().find(|sdk| sdk["name"] == tool).map(|sdk| {
                    (
                        crate::apps::mcp::internal_name(app_id, tool),
                        sdk["inputSchema"].clone(),
                    )
                })
            } else {
                crate::apps::mcp::target(app_id, tool, space)
            };
            let Some((internal, schema)) = target else {
                return tool_error(format!(
                    "{app_id} has no tool called {tool}. app_tools lists the ones it has."
                ));
            };
            let input = match &arguments["input"] {
                Value::Null => json!({}),
                Value::Object(_) => arguments["input"].clone(),
                _ => {
                    return tool_error(
                        "input should be an object matching the tool's input schema.".into(),
                    )
                }
            };
            let problems = crate::apps::schema_check::problems(&schema, &input);
            if !problems.is_empty() {
                let shown: Vec<String> = problems.into_iter().take(MAX_PROBLEMS).collect();
                return tool_error(format!(
                    "Nothing was run: {} Fix the input against the tool's input schema and call again.",
                    shown.join(" ")
                ));
            }
            let host = AppToolHost { app: app.clone() };
            match host
                .call(LocalToolCall {
                    run_id: run_id.to_owned(),
                    call_id,
                    turn: 0,
                    name: internal,
                    input,
                })
                .await
            {
                LocalToolOutcome::Result(value) => {
                    if value.get("content").is_some_and(Value::is_array) {
                        value
                    } else if value.is_object() {
                        structured(value)
                    } else {
                        structured(json!({ "result": value }))
                    }
                }
                LocalToolOutcome::Rejected { code, message } => rejected(&code, &message),
            }
        }
        _ => tool_error(format!("There is no tool named {name}.")),
    }
}
