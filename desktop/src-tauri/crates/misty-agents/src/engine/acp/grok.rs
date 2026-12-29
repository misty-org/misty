use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::engine::items::{Question, QuestionOption};

pub const ASK_METHOD: &str = "_x.ai/ask_user_question";
pub const EXIT_PLAN_METHOD: &str = "x.ai/exit_plan_mode";
pub const TOGGLE_PLAN_METHOD: &str = "_x.ai/toggle_plan_mode";
pub const NO_PLAN: &str = "No plan written yet.";

/// Lets Grok and what it starts write only in its folder, its own data folder and the temporary folders.
pub const SANDBOX_ARGS: [&str; 2] = ["--sandbox", "workspace"];

pub fn is_sandboxed(args: &[OsString]) -> bool {
    args.windows(2).any(|pair| pair == SANDBOX_ARGS)
}

pub fn is_exit_plan(method: &str) -> bool {
    method.trim_start_matches('_') == EXIT_PLAN_METHOD
}

pub fn spawns_subagent(name: &str) -> bool {
    let name = name.to_ascii_lowercase().replace([' ', '-'], "_");
    name.contains("spawn_subagent") || name.contains("invoke_subagent")
}

pub fn subagent_in_background(input: &Value) -> bool {
    input["run_in_background"].as_bool() != Some(false)
}

pub fn args(
    always_approve: bool,
    model: Option<&str>,
    effort: Option<&str>,
    extra: &[OsString],
) -> Vec<OsString> {
    let mut args: Vec<OsString> = extra.to_vec();
    args.extend(["agent".into(), "--no-leader".into()]);
    if always_approve {
        args.push("--always-approve".into());
    }
    if let Some(model) = model {
        args.push("-m".into());
        args.push(model.into());
    }
    if let Some(effort) = effort {
        args.push("--effort".into());
        args.push(effort.into());
    }
    args.push("stdio".into());
    args
}

pub fn env(always_approve: bool) -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = vec![
        ("GROK_DISABLE_AUTOUPDATER".into(), "1".into()),
        ("GROK_MEMORY".into(), "0".into()),
    ];
    if always_approve {
        env.push(("GROK_SANDBOX".into(), "workspace".into()));
    }
    env
}

pub fn questions(params: &Value) -> Vec<Question> {
    params["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(at, question)| {
            let header = question["header"]
                .as_str()
                .map(str::trim)
                .filter(|header| !header.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Q{}", at + 1));
            Question {
                id: format!("{at}"),
                header: Some(header),
                question: question["question"].as_str().unwrap_or("").to_owned(),
                options: question["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|option| {
                        Some(QuestionOption {
                            id: None,
                            label: option["label"].as_str()?.to_owned(),
                            description: option["description"].as_str().map(str::to_owned),
                            preview: None,
                        })
                    })
                    .collect(),
                multiple: question["multiSelect"].as_bool().unwrap_or(false),
                free_text: true,
            }
        })
        .collect()
}

pub fn question_answer(answers: Option<&Value>) -> Result<Value, &'static str> {
    let Some(answers) = answers else {
        return Ok(json!({ "outcome": "cancelled" }));
    };
    let map = answers
        .as_object()
        .ok_or("answers must be keyed by question")?;
    for choice in map.values() {
        let label = choice.is_string();
        let labels = matches!(choice, Value::Array(list) if list.iter().all(Value::is_string));
        if !label && !labels {
            return Err("an answer must be a label or a list of labels");
        }
    }
    Ok(json!({ "outcome": "accepted", "answers": Value::Object(map.clone()) }))
}

pub fn plan_answer(approved: bool, note: Option<&str>) -> Value {
    if approved {
        json!({ "outcome": "approved" })
    } else {
        json!({ "outcome": "revise", "feedback": note.unwrap_or("") })
    }
}

pub fn plan_of(params: &Value, fallback: &str) -> (String, String) {
    let plan = params["planContent"]
        .as_str()
        .map(str::trim)
        .filter(|plan| !plan.is_empty())
        .unwrap_or(NO_PLAN)
        .to_owned();
    let native = params["toolCallId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .unwrap_or(fallback)
        .to_owned();
    (plan, native)
}

pub fn home(env: &[(OsString, OsString)]) -> Option<PathBuf> {
    let get = |key: &str| {
        env.iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| PathBuf::from(value))
    };
    get("GROK_HOME").or_else(|| get("HOME").map(|home| home.join(".grok")))
}

fn active(state: &Value) -> bool {
    match state {
        Value::String(text) => {
            text.eq_ignore_ascii_case("active") || text.eq_ignore_ascii_case("pending")
        }
        Value::Object(map) => map.iter().any(|(key, value)| match value {
            Value::Bool(on) => {
                *on && matches!(
                    key.as_str(),
                    "active" | "isActive" | "is_active" | "enabled"
                )
            }
            other => active(other),
        }),
        _ => false,
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads only Grok's own plan_mode.json flag for one session, in Grok's home"
)]
pub fn saved_plan_on(home: &Path, session: &str) -> bool {
    if session.is_empty() || session.contains(['/', '\\']) || session.contains("..") {
        return false;
    }
    let Ok(folders) = std::fs::read_dir(home.join("sessions")) else {
        return false;
    };
    folders.flatten().any(|folder| {
        std::fs::read_to_string(folder.path().join(session).join("plan_mode.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .is_some_and(|state| active(&state))
    })
}

#[cfg(test)]
#[path = "grok_tests.rs"]
mod tests;
