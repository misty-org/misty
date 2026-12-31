//! How each agent is made to ask before it acts.
//!
//! Many agents act alone unless told otherwise. Misty starts each one in its own asking mode and lets
//! the person's chosen mode decide what those questions need. An agent that can't be put in that mode
//! doesn't start.

use std::sync::Arc;

use serde_json::{json, Value};

use super::agent::Env;
use super::{lock, Shared, CALL_TIMEOUT};
use crate::engine::harness::AdapterError;
use crate::engine::modes::MistyMode;

/// A choice the agent lists for its session, and the value that goes with each amount of trust.
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    pub id: &'static str,
    pub ask: &'static str,
    pub edits: Option<&'static str>,
    /// It can judge for itself which steps are safe enough not to ask about.
    pub auto: Option<&'static str>,
    pub full: &'static str,
    /// Older versions without the setting still ask about everything.
    pub optional: bool,
}

impl Setting {
    /// The setting most agents have, which they call `mode`.
    pub const fn mode(ask: &'static str, auto: Option<&'static str>, full: &'static str) -> Self {
        Self {
            id: "mode",
            ask,
            edits: None,
            auto,
            full,
            optional: false,
        }
    }

    /// The value for the person's chosen mode.
    /// In Misty's Auto judge mode, keep the CLI in its asking mode so every file write and command
    /// routes through `MistyGate` (`auto_judge::evaluate`, hardcoded guardrails, and plain-word rules).
    pub fn value(&self, mode: MistyMode) -> &'static str {
        match mode {
            MistyMode::Supervised | MistyMode::Plan | MistyMode::Auto => self.ask,
            MistyMode::AcceptEdits => self.edits.unwrap_or(self.ask),
            MistyMode::FullAccess => self.full,
        }
    }
}

/// Takes one of a program's environment variables away.
pub fn unset(env: &mut Env, name: &str) {
    env.retain(|(key, _)| key.to_str() != Some(name));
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
    let Some(setting) = shared.flavor.setting() else {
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
    shared.flavor.made_to_ask(shared, session).await
}

/// Puts one option on `value`, if the agent has it and isn't there already.
pub async fn choose_if_offered(
    shared: &Arc<Shared>,
    session: &str,
    id: &str,
    value: &str,
) -> Result<(), AdapterError> {
    let options = lock(&shared.options).clone();
    match option(&options, id) {
        Some(listed) if listed["currentValue"] != value && offers(listed, value) => {
            let id = listed["id"].as_str().unwrap_or(id);
            choose(shared, session, id, value).await.map(drop)
        }
        _ => Ok(()),
    }
}
