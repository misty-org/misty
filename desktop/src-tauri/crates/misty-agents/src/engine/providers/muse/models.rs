//! The models Muse offers, read from a server that can do nothing else.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::engine::transport::{CommandSpec, LocalSpawner, Spawned, Spawner, Stdin};

use super::{launch, wire};

const EFFORTS: [(&str, &str); 8] = [
    ("none", "None"),
    ("minimal", "Minimal"),
    ("low", "Low"),
    ("medium", "Medium"),
    ("high", "High"),
    ("xhigh", "Extra High"),
    ("max", "Max"),
    ("ultra", "Ultra"),
];
/// What a model that doesn't list its efforts is known to take.
const USUAL_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
const USUAL_EFFORT: &str = "high";

/// Muse's own name for an effort, or `None` when it has no such one.
pub fn effort_named(effort: &str) -> Option<&'static str> {
    EFFORTS
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(effort.trim()))
        .map(|(id, _)| *id)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MuseEffort {
    pub id: String,
    pub name: String,
    pub about: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MuseModel {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub efforts: Vec<MuseEffort>,
    pub default_effort: Option<String>,
}

fn title(id: &str) -> String {
    id.split('-')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut letters = word.chars();
            letters
                .next()
                .map(|first| first.to_uppercase().chain(letters).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn efforts(model: &Value) -> Vec<MuseEffort> {
    let about = |id: &str| {
        model["reasoningEffortVariants"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|one| one["tier"] == id)
            .and_then(|one| one["description"].as_str())
            .map(str::trim)
            .filter(|words| !words.is_empty())
            .map(str::to_owned)
    };
    let listed: Vec<&str> = match model["variants"].as_array() {
        Some(listed) => listed.iter().filter_map(Value::as_str).collect(),
        None => USUAL_EFFORTS.to_vec(),
    };
    EFFORTS
        .iter()
        .filter(|(id, _)| listed.contains(id))
        .map(|(id, name)| MuseEffort {
            id: (*id).to_owned(),
            name: (*name).to_owned(),
            about: about(id),
        })
        .collect()
}

pub fn read(answer: &Value) -> Vec<MuseModel> {
    if answer["providerId"]
        .as_str()
        .is_some_and(|provider| provider != wire::PROVIDER_ID)
    {
        return Vec::new();
    }
    let mut models: Vec<MuseModel> = Vec::new();
    for told in answer["models"].as_array().into_iter().flatten() {
        let Some(id) = told["modelId"].as_str().filter(|id| !id.trim().is_empty()) else {
            continue;
        };
        let other = told["providerId"]
            .as_str()
            .is_some_and(|provider| provider != wire::PROVIDER_ID);
        if other || models.iter().any(|model| model.id == id) {
            continue;
        }
        let label = told["displayLabel"].as_str().map_or("", str::trim);
        let name = if label.is_empty() || (label == id && id.starts_with("muse-")) {
            title(id)
        } else {
            label.to_owned()
        };
        let efforts = efforts(told);
        let default_effort = told["defaultReasoningEffort"]
            .as_str()
            .or_else(|| {
                told["variants"]
                    .as_array()
                    .is_none()
                    .then_some(USUAL_EFFORT)
            })
            .filter(|effort| efforts.iter().any(|one| one.id == *effort))
            .map(str::to_owned)
            .or_else(|| efforts.first().map(|one| one.id.clone()));
        models.push(MuseModel {
            id: id.to_owned(),
            name,
            is_default: told["isDefault"] == true,
            efforts,
            default_effort,
        });
    }
    models
}

async fn say(stdin: &mut Stdin, frame: Value) -> Result<(), String> {
    let line = format!("{frame}\n");
    stdin
        .write_all(line.as_bytes())
        .await
        .map_err(|error| error.to_string())?;
    stdin.flush().await.map_err(|error| error.to_string())
}

async fn ask(spawned: &mut Spawned) -> Result<Vec<MuseModel>, String> {
    let stdin = &mut spawned.stdin;
    let mut lines = BufReader::new(&mut spawned.stdout).lines();
    say(
        stdin,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": launch::initialize(false) }),
    )
    .await?;
    loop {
        let line = lines
            .next_line()
            .await
            .map_err(|error| error.to_string())?
            .ok_or("Muse stopped before it listed its models.")?;
        let Ok(frame) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        if frame.get("method").is_some() {
            continue;
        }
        if let Some(error) = frame["error"]["message"].as_str() {
            return Err(crate::engine::redact::redact_secrets(error));
        }
        match frame["id"].as_u64() {
            Some(1) => {
                launch::greeted(&frame["result"])?;
                say(stdin, json!({ "jsonrpc": "2.0", "method": "initialized" })).await?;
                say(
                    stdin,
                    json!({ "jsonrpc": "2.0", "id": 2, "method": "model/list", "params": {} }),
                )
                .await?;
            }
            Some(2) => return Ok(read(&frame["result"])),
            _ => {}
        }
    }
}

/// Asks Muse for its models. No chat starts and nothing is kept.
pub async fn list(
    binary: PathBuf,
    env: Vec<(OsString, OsString)>,
    folder: PathBuf,
    limit: Duration,
) -> Result<Vec<MuseModel>, String> {
    let spec = CommandSpec {
        program: binary,
        args: launch::LIST_ARGS.iter().map(OsString::from).collect(),
        env: launch::own_env(&env),
        cwd: folder,
    };
    let mut spawned = LocalSpawner
        .spawn(spec)
        .await
        .map_err(|error| format!("Muse couldn't start: {error}"))?;
    let asked = tokio::time::timeout(limit, ask(&mut spawned)).await;
    spawned.control.kill().await;
    asked.unwrap_or_else(|_| Err("Muse didn't list its models in time.".to_owned()))
}
