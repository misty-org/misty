//! Turns a row of `tools/more/space.rs` into the request it stands for.

use reqwest::Method;
use serde_json::{json, Map, Value};

use super::dispatch::{enc, qs, str_field};
use super::requests::Ask;
use crate::tools::more::space::{is_general, request};
use crate::tools::SpaceStep;

/// The times an agent takes away by leaving them empty.
const TIMES: &[&str] = &["custom_expires_at", "ends_at"];

pub(super) fn ask(step: SpaceStep, args: &Value) -> Ask {
    let request = request(step, args);
    let mut body: Map<String, Value> = request
        .body
        .iter()
        .filter_map(|(field, name)| Some(((*name).to_owned(), sent(args, field, name)?)))
        .collect();
    if step == SpaceStep::NotificationsSet {
        if let Some(overrides) = notices_of_a_place(args) {
            body.insert("overrides".into(), overrides);
        }
    }
    let mut pairs: Vec<(&str, String)> = request
        .query
        .iter()
        .filter_map(|(field, name)| Some((*name, plain(&sent(args, field, name)?))))
        .collect();
    if request.in_parts {
        let mut given: Vec<&str> = body.keys().map(String::as_str).collect();
        given.sort_unstable();
        // Without a name the server would replace everything.
        let given = if given.is_empty() {
            "none".to_owned()
        } else {
            given.join(",")
        };
        pairs.push(("fields", given));
    }
    Ask {
        path: format!(
            "{}{}",
            filled(request.path, args),
            more(request.path, &pairs)
        ),
        body: (request.method != Method::GET).then_some(Value::Object(body)),
        method: request.method,
    }
}

/// A field as the server wants it, or none when it wasn't given.
fn sent(args: &Value, field: &str, name: &str) -> Option<Value> {
    let value = args.get(field).filter(|value| !value.is_null())?;
    let text = value.as_str().map(str::trim);
    Some(match (name, text) {
        ("content", Some(text)) => json!([{ "type": "text", "text": text }]),
        ("conversation_id" | "target_conversation_id", Some(channel)) if is_general(channel) => {
            json!("")
        }
        (name, Some("")) if TIMES.contains(&name) => Value::Null,
        _ => value.clone(),
    })
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(_) | Value::Bool(_) => value.to_string(),
        _ => String::new(),
    }
}

/// The path with what the agent gave in its places. Each one stays a single part, whatever is in it.
fn filled(path: &str, args: &Value) -> String {
    let (path, _) = path.split_once('?').unwrap_or((path, ""));
    let parts = path.split('/').map(|part| {
        match part
            .strip_prefix('{')
            .and_then(|part| part.strip_suffix('}'))
        {
            Some(field) => enc(str_field(args, field)),
            None => part.to_owned(),
        }
    });
    parts.collect::<Vec<_>>().join("/")
}

/// What comes after the path: what it always asks for, and then what the agent gave.
fn more(path: &str, pairs: &[(&str, String)]) -> String {
    let pairs: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let given = qs(&pairs);
    match path.split_once('?') {
        Some((_, always)) if given.is_empty() => format!("?{always}"),
        Some((_, always)) => format!("?{always}&{}", &given[1..]),
        None => given,
    }
}

/// What notifies the owner in a Space or a channel, under the name the app keeps it by.
fn notices_of_a_place(args: &Value) -> Option<Value> {
    let space = str_field(args, "spaceId");
    if space.is_empty() {
        return None;
    }
    let place = match str_field(args, "channelId") {
        "" => format!("space:{space}"),
        channel if is_general(channel) => format!("channel:{space}/everyone"),
        channel => format!("channel:{space}/{channel}"),
    };
    let mut said = Map::new();
    for (field, name) in [
        ("level", "level"),
        ("muted", "muted_forever"),
        ("mutedUntil", "muted_until"),
    ] {
        match args.get(field) {
            None | Some(Value::Null) => {}
            Some(Value::String(text)) if text.trim().is_empty() => {}
            Some(value) => {
                said.insert(name.into(), value.clone());
            }
        }
    }
    Some(json!({ place: said }))
}

#[cfg(test)]
#[path = "mcp_space_tests.rs"]
mod tests;
