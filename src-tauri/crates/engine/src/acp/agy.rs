// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/agy.rs. Changed by Misty.
use std::ffi::OsString;
use std::path::PathBuf;

use serde_json::{json, Map, Value};

use crate::items::{Question, QuestionOption};

const LEVELS: &[&str] = &["minimal", "low", "medium", "high", "xhigh", "max", "ultra"];

pub fn initialization(base: Value) -> Value {
    let mut params = base;
    params["clientCapabilities"]["elicitation"] = json!({ "form": {} });
    params
}

pub fn mcp_capable(agent: &Value) -> Value {
    let mut agent = agent.clone();
    if agent.get("agentCapabilities").is_some_and(Value::is_object) {
        agent["agentCapabilities"]["mcpCapabilities"]["http"] = json!(true);
    }
    agent
}

pub fn args(sandbox: bool, dirs: &[PathBuf], extra: &[OsString]) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["acp".into(), "--process-per-session".into()];
    if sandbox {
        args.push("--sandbox".into());
    }
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        if dir.as_os_str().is_empty() || !seen.insert(dir.clone()) {
            continue;
        }
        args.push("--add-dir".into());
        args.push(dir.clone().into_os_string());
    }
    args.extend(extra.iter().cloned());
    args
}

pub fn encodes_effort(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    ["-minimal", "-low", "-medium", "-high", "-xhigh", "-max"]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

pub fn nearest_level(requested: &str, options: &Value) -> Option<String> {
    let choices: Vec<&str> = options
        .as_array()?
        .iter()
        .find(|option| option["id"] == "thought_level" || option["category"] == "thought_level")?
        .get("options")?
        .as_array()?
        .iter()
        .filter_map(|choice| choice["value"].as_str())
        .collect();
    if let Some(same) = choices
        .iter()
        .find(|choice| choice.eq_ignore_ascii_case(requested))
    {
        return Some((*same).to_owned());
    }
    let rank = |value: &str| {
        LEVELS
            .iter()
            .position(|level| level.eq_ignore_ascii_case(value))
    };
    let wanted = rank(requested)?;
    choices
        .iter()
        .filter_map(|choice| Some((rank(choice)?.abs_diff(wanted), *choice)))
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, choice)| choice.to_owned())
}

pub fn served(model: Option<String>, effort: Option<String>) -> (Option<String>, Option<String>) {
    match (model, effort) {
        (Some(model), Some(level)) if !encodes_effort(&model) => {
            (Some(format!("{model}-{level}")), None)
        }
        other => other,
    }
}

fn plain(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

pub fn fields(params: &Value) -> Option<Vec<Value>> {
    if params["mode"] != "form" {
        return None;
    }
    let properties = params["requestedSchema"]["properties"].as_object()?;
    let mut keys: Vec<&String> = properties
        .keys()
        .filter(|key| {
            !key.strip_suffix("_other")
                .is_some_and(|base| properties.contains_key(base))
        })
        .collect();
    keys.sort_by_key(|key| {
        let digits: String = key.chars().filter(char::is_ascii_digit).collect();
        (digits.parse::<u64>().unwrap_or(u64::MAX), key.to_string())
    });
    let fields: Vec<Value> = keys
        .into_iter()
        .enumerate()
        .map(|(index, key)| {
            let field = &properties[key];
            let multi = field["type"] == "array";
            let holder = if multi { &field["items"] } else { field };
            let choices: Vec<(Value, String)> = ["oneOf", "anyOf"]
                .iter()
                .find_map(|list| holder[*list].as_array())
                .map(|list| {
                    list.iter()
                        .filter(|choice| !choice["const"].is_null())
                        .map(|choice| {
                            let value = choice["const"].clone();
                            let label = choice["title"]
                                .as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| plain(&value));
                            (value, label)
                        })
                        .collect()
                })
                .or_else(|| {
                    holder["enum"].as_array().map(|list| {
                        list.iter()
                            .map(|value| (value.clone(), plain(value)))
                            .collect()
                    })
                })
                .unwrap_or_default();
            let other = format!("{key}_other");
            let question = field["title"]
                .as_str()
                .or_else(|| params["message"].as_str())
                .unwrap_or_default();
            json!({
                "key": key,
                "question": question,
                "header": format!("Q{}", index + 1),
                "multiSelect": multi,
                "options": choices.iter().map(|(_, label)| json!({ "label": label })).collect::<Vec<_>>(),
                "values": choices.iter().map(|(value, _)| value.clone()).collect::<Vec<_>>(),
                "other": properties.contains_key(&other).then_some(other),
            })
        })
        .collect();
    (!fields.is_empty()).then_some(fields)
}

pub fn questions(fields: &[Value]) -> Vec<Question> {
    fields
        .iter()
        .map(|field| Question {
            id: field["key"].as_str().unwrap_or("").to_owned(),
            header: field["header"].as_str().map(str::to_owned),
            question: field["question"].as_str().unwrap_or("").to_owned(),
            options: field["options"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|option| {
                    Some(QuestionOption {
                        id: None,
                        label: option["label"].as_str()?.to_owned(),
                        description: None,
                        preview: None,
                    })
                })
                .collect(),
            multiple: field["multiSelect"] == true,
            free_text: field["other"].is_string()
                || field["options"].as_array().is_none_or(Vec::is_empty),
        })
        .collect()
}

pub fn form_answer(fields: &Value, answers: Option<&Value>) -> Result<Value, &'static str> {
    let Some(answers) = answers else {
        return Ok(json!({ "action": "cancel" }));
    };
    let answers = answers
        .as_object()
        .ok_or("Antigravity's answers must be keyed by the question")?;
    let mut content = Map::new();
    for field in fields.as_array().ok_or("Antigravity's form is missing")? {
        let key = field["key"]
            .as_str()
            .ok_or("Antigravity's form has no field id")?;
        let Some(answer) = answers.get(field["question"].as_str().unwrap_or_default()) else {
            continue;
        };
        let given: Vec<&str> = match answer {
            Value::String(text) => vec![text.as_str()],
            Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
            _ => return Err("Antigravity's answer must be a label or a list of labels"),
        };
        let mut picked = Vec::new();
        let mut own = Vec::new();
        for text in given {
            let at = field["options"]
                .as_array()
                .and_then(|options| options.iter().position(|option| option["label"] == text));
            match at.map(|at| field["values"][at].clone()) {
                Some(value) => picked.push(value),
                None => own.push(text),
            }
        }
        let has_options = field["options"]
            .as_array()
            .is_some_and(|options| !options.is_empty());
        if field["multiSelect"] == true {
            if !picked.is_empty() {
                content.insert(key.into(), Value::Array(picked));
            }
        } else if let Some(value) = picked.into_iter().next() {
            content.insert(key.into(), value);
        }
        if own.is_empty() {
            continue;
        }
        match field["other"].as_str() {
            Some(other) => {
                content.insert(other.into(), json!(own.join("; ")));
            }
            None if !has_options => {
                content.insert(key.into(), json!(own.join("; ")));
            }
            None => return Err("This question only takes one of its options"),
        }
    }
    Ok(json!({ "action": "accept", "content": content }))
}

#[cfg(test)]
#[path = "agy_tests.rs"]
mod tests;
