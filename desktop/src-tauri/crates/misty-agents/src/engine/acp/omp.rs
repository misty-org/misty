//! OMP asks twice about a command: first the usual way, then with a form of its own. For everything
//! else it sends only the form, and it says no by itself to a client that can't show one.

use serde_json::{json, Value};

/// What the choices of a form are called here, so an answer can be told from an ordinary one.
const FORM: &str = "form:";
const APPROVE: &str = "Approve";
const DENY: &str = "Deny";

/// OMP's question about a tool as an ordinary permission question, or nothing for any other form.
pub fn permission(params: &Value) -> Option<Value> {
    let (tool, about) = params["message"]
        .as_str()?
        .strip_prefix("Allow tool: ")
        .map(|asked| asked.split_once('\n').unwrap_or((asked, "")))?;
    if params["requestedSchema"]["properties"]["value"]["enum"] != json!([APPROVE, DENY]) {
        return None;
    }
    let tool = tool.trim();
    // Only these two name everything they touch. The rest are asked about without a path.
    let path = || about.lines().next()?.strip_prefix("Path: ");
    let (kind, input, title) = match tool {
        "bash" => {
            let command = about.strip_prefix("Command: ").unwrap_or(about);
            ("execute", json!({ "command": command }), command.to_owned())
        }
        "write" | "read" => {
            let kind = if tool == "write" { "edit" } else { "read" };
            let input = path().map_or(Value::Null, |path| json!({ "path": path }));
            let title = path().map_or_else(|| tool.to_owned(), |path| format!("{tool} {path}"));
            (kind, input, title)
        }
        "edit" => ("edit", Value::Null, format!("{tool} {about}")),
        _ => ("other", Value::Null, format!("{tool} {about}")),
    };
    Some(json!({
        "toolCall": { "title": title.trim(), "kind": kind, "rawInput": input },
        "options": [
            { "optionId": format!("{FORM}{APPROVE}"), "name": APPROVE, "kind": "allow_once" },
            { "optionId": format!("{FORM}{DENY}"), "name": DENY, "kind": "reject_once" },
        ],
    }))
}

/// The reply to the form, if this choice came from one.
pub fn reply(option: &str) -> Option<Value> {
    let value = option.strip_prefix(FORM)?;
    Some(json!({ "action": "accept", "content": { "value": value } }))
}

pub fn approved() -> Value {
    json!({ "action": "accept", "content": { "value": APPROVE } })
}

#[cfg(test)]
#[path = "omp_tests.rs"]
mod tests;
