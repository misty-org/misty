//! How each agent is made to ask before it acts.
//!
//! Many agents act alone unless told otherwise. Misty starts each one in its own asking mode and lets
//! the person's chosen mode decide what those questions need. An agent that can't be put in that mode
//! doesn't start.

use std::ffi::OsString;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{lock, Shared, CALL_TIMEOUT};
use crate::engine::adapter::AdapterError;
use crate::engine::engine::AcpFlavor;
use crate::engine::modes::MistyMode;

/// A choice the agent lists for its session, and the value that goes with each amount of trust.
struct Setting {
    id: &'static str,
    ask: &'static str,
    edits: Option<&'static str>,
    auto: Option<&'static str>,
    full: &'static str,
    /// Older versions without the setting still ask about everything.
    optional: bool,
}

const fn mode(ask: &'static str, auto: Option<&'static str>, full: &'static str) -> Setting {
    Setting {
        id: "mode",
        ask,
        edits: None,
        auto,
        full,
        optional: false,
    }
}

fn setting(flavor: AcpFlavor) -> Option<Setting> {
    Some(match flavor {
        AcpFlavor::Copilot => Setting {
            id: "allow_all",
            optional: true,
            ..mode("off", Some("auto"), "on")
        },
        AcpFlavor::Droid => mode("normal", Some("auto-medium"), "auto-high"),
        AcpFlavor::QwenCode => mode("default", Some("auto"), "yolo"),
        // Kimi's own names: `yolo` still stops for risky steps and `auto` never does.
        AcpFlavor::Kimi => mode("default", Some("yolo"), "auto"),
        AcpFlavor::Goose => mode("approve", Some("smart_approve"), "auto"),
        AcpFlavor::Qoder => mode("default", Some("auto"), "yolo"),
        // Vibe starts by accepting edits, Ante and MiniMax by judging for themselves.
        AcpFlavor::MistralVibe => mode("ask", None, "auto-approve"),
        AcpFlavor::Ante => mode("strict", None, "yolo"),
        AcpFlavor::CommandCode => mode("default", None, "bypass"),
        AcpFlavor::Autohand => mode("default", None, "yolo"),
        AcpFlavor::Crush => mode("normal", None, "yolo"),
        AcpFlavor::MiniMaxCode => Setting {
            id: "permissionMode",
            ..mode("default", Some("auto"), "bypassPermissions")
        },
        AcpFlavor::Codebuddy => mode("default", Some("auto"), "fullAccess"),
        // Devin can't ask before an edit. Its `ask` changes nothing at all.
        AcpFlavor::Devin => Setting {
            edits: Some("accept-edits"),
            ..mode("ask", Some("smart"), "bypass")
        },
        AcpFlavor::Hermes => mode("ask", None, "session"),
        AcpFlavor::Reasonix => mode("default", None, "bypass"),
        _ => return None,
    })
}

/// The value this agent needs for the person's chosen mode, if it has a setting for it.
/// In Misty's Auto judge mode, keep the CLI in its asking mode so every file write and command
/// routes through `MistyGate` (`auto_judge::evaluate`, hardcoded guardrails, and plain-word rules).
pub fn value(flavor: AcpFlavor, mode: MistyMode) -> Option<&'static str> {
    let setting = setting(flavor)?;
    Some(match mode {
        MistyMode::Supervised | MistyMode::Plan | MistyMode::Auto => setting.ask,
        MistyMode::AcceptEdits => setting.edits.unwrap_or(setting.ask),
        MistyMode::FullAccess => setting.full,
    })
}

/// Whether the agent judges for itself which steps are safe enough not to ask about.
pub fn has_auto(flavor: AcpFlavor) -> bool {
    setting(flavor).is_some_and(|setting| setting.auto.is_some())
}

/// Whether Misty puts this agent in its asking mode, so the chosen mode answers for it.
pub(super) fn misty_decides(flavor: AcpFlavor) -> bool {
    !matches!(
        flavor,
        AcpFlavor::Generic
            | AcpFlavor::Grok
            | AcpFlavor::Agy
            | AcpFlavor::Gemini
            | AcpFlavor::Cursor
            | AcpFlavor::Muse
    )
}

pub(super) fn args(flavor: AcpFlavor, asks: bool) -> Vec<OsString> {
    let args: &[&str] = match (flavor, asks) {
        (AcpFlavor::Omp, true) => &["--approval-mode", "always-ask"],
        (AcpFlavor::Omp, false) => &["--approval-mode", "yolo"],
        (AcpFlavor::Cline, true) => &["--auto-approve", "false"],
        (AcpFlavor::Cline, false) => &["--auto-approve", "true"],
        (AcpFlavor::QoderCn, true) => &["--permission-mode", "default"],
        (AcpFlavor::QoderCn, false) => &["--permission-mode", "bypass_permissions"],
        // Its strictest matching rule wins, so the person's own settings can't loosen these.
        (AcpFlavor::Auggie, true) => &[
            "--permission",
            "bash:ask-user",
            "--permission",
            "edit:ask-user",
            "--permission",
            "write:ask-user",
            "--permission",
            "web-fetch:ask-user",
        ],
        _ => &[],
    };
    args.iter().map(OsString::from).collect()
}

fn set(env: &mut Vec<(OsString, OsString)>, name: &str, value: &str) {
    unset(env, name);
    env.push((name.into(), value.into()));
}

fn unset(env: &mut Vec<(OsString, OsString)>, name: &str) {
    env.retain(|(key, _)| key.to_str() != Some(name));
}

pub(super) fn env(flavor: AcpFlavor, asks: bool, env: &mut Vec<(OsString, OsString)>) {
    match flavor {
        AcpFlavor::Copilot => {
            unset(env, "COPILOT_ALLOW_ALL");
            unset(env, "COPILOT_ASSISTED_APPROVAL");
        }
        AcpFlavor::Droid => {
            set(env, "DROID_DISABLE_AUTO_UPDATE", "true");
            set(env, "FACTORY_DROID_AUTO_UPDATE_ENABLED", "false");
        }
        AcpFlavor::Kimi => set(env, "KIMI_CODE_NO_AUTO_UPDATE", "1"),
        AcpFlavor::Omp => set(env, "PI_NO_PTY", "1"),
        // Otherwise its sessions move to a shared background process with someone else's environment.
        AcpFlavor::Cline => set(env, "CLINE_SESSION_BACKEND_MODE", "local"),
        AcpFlavor::Hermes => unset(env, "HERMES_YOLO_MODE"),
        AcpFlavor::Dsh => unset(env, "DSH_PERMISSION_MODE"),
        AcpFlavor::OpenCode => ask_by_config(env, "OPENCODE", rules("build"), asks),
        AcpFlavor::OpenRouter => {
            let base = env
                .iter()
                .find(|(key, _)| key.to_str() == Some("OPENROUTER_BASE_URL"))
                .and_then(|(_, value)| value.to_str())
                .filter(|url| !url.trim().is_empty())
                .unwrap_or("https://openrouter.ai/api/v1")
                .to_owned();
            let provider = json!({
                "provider": {
                    "openrouter": {
                        "options": {
                            "baseURL": base,
                            "apiKey": "{env:OPENROUTER_API_KEY}"
                        }
                    }
                }
            });
            merge_opencode_config(env, provider);
            ask_by_config(env, "OPENCODE", rules("build"), asks);
        }
        AcpFlavor::HuggingFace => {
            let base = env
                .iter()
                .find(|(key, _)| key.to_str() == Some("HF_BASE_URL"))
                .and_then(|(_, value)| value.to_str())
                .filter(|url| !url.trim().is_empty())
                .unwrap_or("https://router.huggingface.co/v1")
                .to_owned();
            let provider = json!({
                "provider": {
                    "huggingface": {
                        "npm": "@ai-sdk/openai-compatible",
                        "name": "Hugging Face",
                        "options": {
                            "baseURL": base,
                            "apiKey": "{env:HF_TOKEN}"
                        }
                    }
                }
            });
            merge_opencode_config(env, provider);
            ask_by_config(env, "OPENCODE", rules("build"), asks);
        }
        AcpFlavor::Kilo => {
            set(env, "KILO_ENABLE_QUESTION_TOOL", "false");
            ask_by_config(env, "KILO", rules("code"), asks);
        }
        AcpFlavor::MimoCode => {
            set(env, "MIMOCODE_ENABLE_QUESTION_TOOL", "false");
            ask_by_config(env, "MIMOCODE", rules("build"), asks);
        }
        AcpFlavor::OpenCode2 => {
            set(env, "OPENCODE_CLIENT", "acp");
            set(env, "OPENCODE_ENABLE_QUESTION_TOOL", "false");
            ask_by_config(env, "OPENCODE", ordered_rules("build"), asks);
        }
        _ => {}
    }
}

/// The config that makes OpenCode and the agents built on it ask. A tool from an MCP server is named
/// after the server and the tool, with `_` between them. The person's narrower rules are kept.
fn rules(agent: &str) -> Value {
    let ask = json!({
        "edit": { "*": "ask" },
        "bash": { "*": "ask" },
        "webfetch": "ask",
        "*_*": "ask",
    });
    json!({ "permission": ask, "agent": { agent: { "permission": ask } } })
}

/// The same for version 2, which reads its rules in order and follows the last match.
fn ordered_rules(agent: &str) -> Value {
    let ask: Vec<Value> = ["edit", "shell", "webfetch", "external_directory", "*_*"]
        .iter()
        .map(|action| json!({ "action": action, "resource": "*", "effect": "ask" }))
        .collect();
    json!({ "permissions": ask, "agents": { agent: { "permissions": ask } } })
}

fn merge_opencode_config(env: &mut Vec<(OsString, OsString)>, added: Value) {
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

fn ask_by_config(env: &mut Vec<(OsString, OsString)>, prefix: &str, ask: Value, asks: bool) {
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

fn option<'a>(options: &'a Value, id: &str) -> Option<&'a Value> {
    let options = options.as_array()?;
    options
        .iter()
        .find(|option| option["id"] == id)
        .or_else(|| options.iter().find(|option| option["category"] == id))
}

fn offers(option: &Value, value: &str) -> bool {
    option["options"].as_array().is_some_and(|choices| {
        choices
            .iter()
            .any(|choice| choice["value"] == value || offers(choice, value))
    })
}

/// The ID of the session option that picks the model, if the agent has one.
pub(super) fn model_option(options: &Value) -> Option<String> {
    option(options, "model")?["id"].as_str().map(str::to_owned)
}

async fn choose(
    shared: &Arc<Shared>,
    session: &str,
    id: &str,
    value: &str,
) -> Result<bool, AdapterError> {
    let set = shared
        .call(
            "session/set_config_option",
            json!({ "sessionId": session, "configId": id, "value": value }),
            CALL_TIMEOUT,
        )
        .await?;
    let now = option(&set["configOptions"], id).map(|option| option["currentValue"] == value);
    if now.is_some() {
        *lock(&shared.options) = set["configOptions"].clone();
    }
    Ok(now == Some(true))
}

/// Puts the agent's own setting on `value` and checks that it took.
pub(super) async fn apply(
    shared: &Arc<Shared>,
    session: &str,
    value: &str,
) -> Result<(), AdapterError> {
    let Some(setting) = setting(shared.flavor.0) else {
        return Ok(());
    };
    let options = lock(&shared.options).clone();
    let listed = option(&options, setting.id);
    let done = match listed {
        Some(listed) if offers(listed, value) => {
            let id = listed["id"].as_str().unwrap_or(setting.id);
            choose(shared, session, id, value).await?
        }
        Some(_) => false,
        None if setting.optional => true,
        None if lock(&shared.acp_modes).iter().any(|id| id == value) => {
            shared
                .call(
                    "session/set_mode",
                    json!({ "sessionId": session, "modeId": value }),
                    CALL_TIMEOUT,
                )
                .await?;
            true
        }
        None => false,
    };
    if !done {
        let name = shared.kind.display_name();
        return Err(AdapterError::Protocol(format!(
            "this version of {name} can't be switched to \u{201c}{value}\u{201d}, so Misty can't be sure it asks first. Update {name} and try again."
        )));
    }
    if shared.flavor.0 == AcpFlavor::Copilot {
        leave_autopilot(shared, session).await?;
    }
    Ok(())
}

/// Copilot also has a mode that keeps going by itself, which a resumed session can still be in.
async fn leave_autopilot(shared: &Arc<Shared>, session: &str) -> Result<(), AdapterError> {
    const AGENT: &str = "https://agentclientprotocol.com/protocol/session-modes#agent";
    let options = lock(&shared.options).clone();
    match option(&options, "mode") {
        Some(mode) if mode["currentValue"] != AGENT && offers(mode, AGENT) => {
            let id = mode["id"].as_str().unwrap_or("mode");
            choose(shared, session, id, AGENT).await.map(drop)
        }
        _ => Ok(()),
    }
}
