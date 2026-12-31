//! The settings OpenCode and the agents built on it are started with.

use serde_json::{json, Value};

use crate::engine::providers::acp::agent::{set, Env};
use crate::engine::providers::acp::consent::unset;

/// The config that makes OpenCode and the agents built on it ask. A tool from an MCP server is named
/// after the server and the tool, with `_` between them. The person's narrower rules are kept.
pub fn rules(agent: &str) -> Value {
    let ask = json!({
        "edit": { "*": "ask" },
        "bash": { "*": "ask" },
        "webfetch": "ask",
        "*_*": "ask",
    });
    json!({ "permission": ask, "agent": { agent: { "permission": ask } } })
}

/// The same for version 2, which reads its rules in order and follows the last match.
pub fn ordered_rules(agent: &str) -> Value {
    let ask: Vec<Value> = ["edit", "shell", "webfetch", "external_directory", "*_*"]
        .iter()
        .map(|action| json!({ "action": action, "resource": "*", "effect": "ask" }))
        .collect();
    json!({ "permissions": ask, "agents": { agent: { "permissions": ask } } })
}

/// Adds to the config OpenCode is given for this run.
pub fn add(env: &mut Env, added: Value) {
    let name = "OPENCODE_CONFIG_CONTENT";
    let mut config = env
        .iter()
        .find(|(key, _)| key.to_str() == Some(name))
        .and_then(|(_, kept)| serde_json::from_str::<Value>(kept.to_str()?).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    merge(&mut config, added);
    set(env, name, &config.to_string());
}

/// Makes it ask, whatever its own settings say.
pub fn ask(env: &mut Env, prefix: &str, ask: Value, asks: bool) {
    if !asks {
        return;
    }
    // This one is read after the config and would win over it.
    unset(env, &format!("{prefix}_PERMISSION"));
    let name = format!("{prefix}_CONFIG_CONTENT");
    let mut config = env
        .iter()
        .find(|(key, _)| key.to_str() == Some(name.as_str()))
        .and_then(|(_, kept)| serde_json::from_str::<Value>(kept.to_str()?).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    merge(&mut config, ask);
    set(env, &name, &config.to_string());
}

fn merge(kept: &mut Value, added: Value) {
    match (kept, added) {
        (Value::Object(kept), Value::Object(added)) => {
            for (key, value) in added {
                merge(kept.entry(key).or_insert(Value::Null), value);
            }
        }
        (Value::Array(kept), Value::Array(added)) => kept.extend(added),
        (kept, added) => *kept = added,
    }
}

/// The address in one of the program's environment variables, or the usual one.
pub fn address(env: &Env, name: &str, usual: &str) -> String {
    env.iter()
        .find(|(key, _)| key.to_str() == Some(name))
        .and_then(|(_, value)| value.to_str())
        .filter(|url| !url.trim().is_empty())
        .unwrap_or(usual)
        .to_owned()
}
