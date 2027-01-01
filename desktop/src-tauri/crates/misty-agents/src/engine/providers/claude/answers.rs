use serde_json::{json, Map, Value};

use crate::engine::approvals::{declined_message, ApprovalDecision, DECLINED};

pub const DENIED: &str =
    "The person declined this. Do not retry it; continue without it or ask them.";

pub fn control_response(request_id: &str, response: Value) -> String {
    json!({
        "type": "control_response",
        "response": { "subtype": "success", "request_id": request_id, "response": response },
    })
    .to_string()
}

pub fn control_error(request_id: &str, error: &str) -> String {
    json!({
        "type": "control_response",
        "response": { "subtype": "error", "request_id": request_id, "error": error },
    })
    .to_string()
}

pub fn control_request(request_id: &str, request: Value) -> String {
    json!({ "type": "control_request", "request_id": request_id, "request": request }).to_string()
}

pub fn allow(input: &Value) -> Value {
    json!({ "behavior": "allow", "updatedInput": input })
}

pub fn deny(message: &str) -> Value {
    json!({ "behavior": "deny", "message": message })
}

/// What a step gets before it runs: `ask` for the person, or `deny`.
pub fn hook(decision: &str, why: &str) -> Value {
    json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": decision,
            "permissionDecisionReason": why,
        },
    })
}

/// Makes Claude Code show every step before it takes it, whatever mode it is in and whatever settings a project
/// brings. It waits a day for the answer.
pub fn show_every_step() -> Value {
    json!({
        "subtype": "initialize",
        "hooks": {
            "PreToolUse": [{ "matcher": null, "hookCallbackIds": ["guard"], "timeout": 86_400 }],
        },
    })
}

pub fn session_permissions(suggestions: &Value) -> Vec<Value> {
    suggestions
        .as_array()
        .into_iter()
        .flatten()
        .filter(|suggestion| suggestion["type"].as_str() == Some("addRules"))
        .map(|suggestion| {
            let mut suggestion = suggestion.clone();
            suggestion["destination"] = json!("session");
            suggestion
        })
        .collect()
}

pub fn approval(decision: &ApprovalDecision, input: &Value, suggestions: &Value) -> Value {
    match decision {
        ApprovalDecision::AllowOnce => allow(input),
        ApprovalDecision::AllowThread | ApprovalDecision::AllowAlways => {
            let mut answer = allow(input);
            let rules = session_permissions(suggestions);
            if !rules.is_empty() {
                answer["updatedPermissions"] = Value::Array(rules);
            }
            answer
        }
        ApprovalDecision::Deny => deny(DENIED),
        ApprovalDecision::DenyWithNote(note) => deny(&declined_message(Some(note))),
        ApprovalDecision::Cancel => {
            json!({ "behavior": "deny", "message": DECLINED, "interrupt": true })
        }
    }
}

pub fn question(input: &Value, answers: Value) -> Value {
    let mut updated = match input {
        Value::Object(map) => map.clone(),
        other => {
            let mut map = Map::new();
            map.insert("questions".into(), other.clone());
            map
        }
    };
    updated.insert("answers".into(), answers);
    allow(&Value::Object(updated))
}

pub fn keep_planning(note: Option<&str>) -> Value {
    let note = note.map(str::trim).filter(|note| !note.is_empty());
    deny(&match note {
        Some(note) => format!(
            "The person reviewed the plan and asked for changes: {note}. Revise the plan and present it again."
        ),
        None => "The person reviewed the plan and asked for changes. Revise the plan and present it again.".to_owned(),
    })
}

pub fn elicitation(accept: bool) -> Value {
    if accept {
        json!({ "action": "accept", "content": {} })
    } else {
        json!({ "action": "decline" })
    }
}

pub fn user_message(text: &str, images: &[(String, String)]) -> Value {
    let content = if images.is_empty() {
        Value::String(text.to_owned())
    } else {
        let mut blocks: Vec<Value> = images
            .iter()
            .map(|(mime, data)| {
                json!({ "type": "image", "source": { "type": "base64", "media_type": mime, "data": data } })
            })
            .collect();
        if !text.trim().is_empty() {
            blocks.push(json!({ "type": "text", "text": text }));
        }
        Value::Array(blocks)
    };
    json!({
        "type": "user",
        "message": { "role": "user", "content": content },
        "parent_tool_use_id": null,
    })
}

pub fn steer_message(text: &str, images: &[(String, String)], uuid: &str) -> Value {
    let mut message = user_message(text, images);
    message["priority"] = json!("next");
    message["uuid"] = json!(uuid);
    message
}
