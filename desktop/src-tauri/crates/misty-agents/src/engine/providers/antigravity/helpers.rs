//! The helpers a call of Antigravity's starts, which can be several at once. Each of them gets a row of its own.

use serde_json::{json, Value};

use super::calls::{bare_tool, swarm};
use super::watch::Worker;
use crate::engine::providers::acp::calls::{words_in, Call};
use crate::engine::providers::acp::dialect::{text, Helper};

const MOST: usize = 64;

/// The session a helper's steps are told in. Its real one is known only later, if at all.
pub fn session_of(native: &str) -> String {
    format!("helper:{native}")
}

pub fn worker_name(input: &Value) -> Option<&str> {
    text(input, "name")
        .map(|name| name.trim_start_matches('@'))
        .filter(|name| !name.is_empty())
}

pub fn count(input: &Value) -> usize {
    let tasks = input["tasks"].as_array().map_or(0, Vec::len);
    let wanted = input["n"].as_u64().unwrap_or(0);
    tasks.max(usize::try_from(wanted).unwrap_or(usize::MAX))
}

/// The input of each helper alone, or nothing when the call starts none.
fn inputs(call: &Call) -> Option<Vec<Value>> {
    if !matches!(call.kind(), None | Some("other")) || call.get("_meta")["is_mcp_tool_call"] == true
    {
        return None;
    }
    let input = call.input();
    match (swarm(call), bare_tool(call)) {
        (Some(("swarm", action)), _) if action.eq_ignore_ascii_case("add") => {
            let many = count(input).min(MOST);
            if many < 2 {
                return Some(vec![input.clone()]);
            }
            let one = |nth: usize| {
                let mut one = input.clone();
                if let Some(fields) = one.as_object_mut() {
                    fields.remove("n");
                    fields.remove("tasks");
                }
                if let Some(name) = worker_name(input) {
                    one["name"] = json!(format!("{name}-{}", nth + 1));
                }
                if let Some(task) = input["tasks"][nth].as_str() {
                    one["tasks"] = json!([task]);
                }
                one
            };
            Some((0..many).map(one).collect())
        }
        (None, Some("start_subagent" | "invoke_subagent")) => {
            match input["Subagents"]
                .as_array()
                .filter(|many| !many.is_empty())
            {
                Some(many) => Some(many.iter().take(MOST).cloned().collect()),
                None => Some(vec![input.clone()]),
            }
        }
        _ => None,
    }
}

fn title(input: &Value) -> Option<String> {
    match (
        worker_name(input),
        text(input, "Role").or_else(|| text(input, "role")),
    ) {
        (Some(name), Some(role)) => Some(format!("@{name} ({role})")),
        (Some(name), None) => Some(format!("@{name}")),
        (None, role) => role.map(str::to_owned),
    }
}

fn prompt(input: &Value) -> String {
    let tasks = input["tasks"].as_array().into_iter().flatten();
    text(input, "Prompt")
        .into_iter()
        .chain(text(input, "brief"))
        .chain(tasks.filter_map(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Who a call starts, and what each of them is told to do.
pub fn workers(native: &str, call: &Call) -> Option<Vec<(Worker, Value)>> {
    let inputs = inputs(call)?;
    let alone = inputs.len() == 1;
    let workers = inputs.into_iter().enumerate().map(|(nth, input)| {
        let worker = Worker {
            native: if alone {
                native.to_owned()
            } else {
                format!("{native}#{}", nth + 1)
            },
            call: native.to_owned(),
            name: worker_name(&input).map(str::to_owned),
            role: text(&input, "Role")
                .or_else(|| text(&input, "role"))
                .unwrap_or("")
                .to_owned(),
            prompt: prompt(&input),
        };
        (worker, input)
    });
    Some(workers.collect())
}

/// The helper a call is shown with. A call that starts several has none, because each has a call of its own.
pub fn helper(native: &str, call: &Call) -> Option<Helper> {
    let inputs = inputs(call)?;
    let [input] = inputs.as_slice() else {
        return None;
    };
    let background = goes_on(call);
    Some(Helper {
        title: title(input).filter(|title| !title.is_empty()),
        prompt: Some(prompt(input)).filter(|prompt| !prompt.is_empty()),
        child: Some(session_of(native)),
        background,
        answer: call
            .get("rawOutput")
            .as_str()
            .map(str::trim)
            .filter(|answer| !answer.is_empty() && !background)
            .map(str::to_owned),
        failed: false,
    })
}

/// Marks a call whose helper goes on after it.
pub fn let_go(call: &Call, update: &mut Value) {
    let mut meta = call.get("_meta").clone();
    if !meta.is_object() {
        meta = json!({});
    }
    meta["misty"] = json!({ "goesOn": true });
    update["_meta"] = meta;
}

fn goes_on(call: &Call) -> bool {
    call.get("_meta")["misty"]["goesOn"] == true
}

/// The chats a call said it started, and whether that is all it said.
pub fn begun(call: &Call) -> Option<Vec<String>> {
    let output = call.get("rawOutput");
    if let Some(child) = text(output, "conversation_id") {
        return Some(vec![child.to_owned()]);
    }
    let words = words_in(output).unwrap_or_default();
    let words = words.trim();
    if words.is_empty() {
        return Some(Vec::new());
    }
    words
        .lines()
        .any(|line| line.starts_with("Created the following subagent"))
        .then(|| {
            words
                .split("\"conversationId\"")
                .skip(1)
                .filter_map(|rest| rest.split('"').nth(1).map(str::to_owned))
                .collect()
        })
}
