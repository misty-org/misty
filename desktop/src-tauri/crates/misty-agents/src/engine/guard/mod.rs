//! The guard: the last wall before an agent loses something for good.
//!
//! [`guard`] hands one step an agent is about to take to nah, which says to go on or that it would do harm. Then a
//! person has to say yes first. It comes after permits, modes and saved answers, and none of them can answer for the
//! person. What nah holds is in its rules, which the person can switch on and off.
//!
//! **What it can't see.** nah reads commands, and the code in them, but not what programs do: a script the agent wrote
//! earlier, what `make` or `npm run` does inside, SQL in a file, or text typed into a shell that is already open.
//! So it is a wall against accidents. Only the sandbox stops an agent that wants to get past it.

mod nah;

pub mod gate;
pub mod link;
pub mod rules;

use std::ffi::OsString;
use std::path::PathBuf;

use serde_json::Value;

use crate::engine::approvals::RequestKind;

/// What the chat says when an engine doesn't show its steps to the guard.
pub const NOT_ASKED: &str =
    "Misty's guard isn't being asked about this agent's steps, so a command that loses work \
won't wait for you. Update the agent, or stop it if that matters here.";

/// What an agent is about to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Command {
        text: String,
        cwd: Option<PathBuf>,
    },
    /// Files a tool deletes without a command.
    Delete {
        paths: Vec<String>,
    },
}

/// Where a run works.
#[derive(Clone, Debug, Default)]
pub struct Place {
    pub folder: PathBuf,
    /// What the run's programs find in their environment, over Misty's own.
    pub env: Vec<(OsString, OsString)>,
    #[cfg(test)]
    pub rules: Option<PathBuf>,
}

impl Place {
    fn rules(&self) -> rules::Rules {
        #[cfg(test)]
        if let Some(folder) = &self.rules {
            return rules::Rules::at(folder);
        }
        rules::Rules::default()
    }
}

const FAILED: &str =
    "Misty couldn't check whether this loses something, so a person has to look at it.";

/// Why a person has to say yes to this step first, or nothing when it may go on. A guard that fails holds the step.
pub async fn guard(act: &Act, place: &Place) -> Option<String> {
    let (text, cwd) = match act {
        Act::Command { text, cwd } => (text.clone(), cwd.as_deref()),
        Act::Delete { paths } => (format!("rm -rf -- {}", quoted(paths)), None),
    };
    nah::holds(
        &text,
        cwd.unwrap_or(&place.folder),
        &place.env,
        &place.rules(),
    )
    .await
    .unwrap_or_else(|failed| {
        tracing::warn!("the guard couldn't check a step: {failed}");
        Some(FAILED.to_owned())
    })
}

/// Each word so that a shell reads it as one.
fn quoted<'a>(words: impl IntoIterator<Item = &'a String>) -> String {
    let words = words.into_iter();
    words
        .map(|word| format!("'{}'", word.replace('\'', r"'\''")))
        .collect::<Vec<_>>()
        .join(" ")
}

fn text_of(input: &Value) -> Option<String> {
    ["command", "cmd", "CommandLine", "commandLine", "script"]
        .iter()
        .find_map(|key| match &input[*key] {
            Value::String(text) => Some(text.clone()),
            // A list of arguments, each quoted so that it stays one word.
            Value::Array(words) => {
                let words: Vec<String> = words
                    .iter()
                    .filter_map(|word| word.as_str().map(str::to_owned))
                    .collect();
                Some(quoted(&words))
            }
            _ => None,
        })
        .filter(|text| !text.trim().is_empty())
}

/// The files a patch deletes.
fn patched(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix("*** Delete File: "))
        .map(|path| path.trim().to_owned())
        .collect()
}

/// The files among nah's own settings that a tool would change. nah judges only commands, so they are asked about as one.
fn in_nah(input: &Value) -> Vec<String> {
    match input {
        Value::String(text) => {
            let lines: Vec<&str> = text.lines().collect();
            let paths = match lines[..] {
                [path] => vec![path],
                _ => lines
                    .iter()
                    .filter_map(|line| line.strip_prefix("*** ")?.split_once(": "))
                    .map(|(_, path)| path)
                    .collect(),
            };
            let paths = paths.into_iter().map(str::trim);
            paths
                .filter(|path| path.split(['/', '\\']).any(|part| part == ".nah"))
                .map(str::to_owned)
                .collect()
        }
        Value::Array(items) => items.iter().flat_map(in_nah).collect(),
        Value::Object(fields) => fields.values().flat_map(in_nah).collect(),
        _ => Vec::new(),
    }
}

/// Reads a tool call of any engine. Nothing comes back for one that neither runs a command nor deletes a file.
pub fn act_of(kind: RequestKind, tool: &str, input: &Value) -> Option<Act> {
    use crate::engine::providers::acp::client_policy::{removes, touches, Touches};
    let raw = if input["rawInput"].is_object() {
        &input["rawInput"]
    } else {
        input
    };
    if tool == "apply_patch" && input["changes"].is_null() {
        let mut paths = patched(&text_of(raw)?);
        paths.extend(in_nah(raw));
        return (!paths.is_empty()).then_some(Act::Delete { paths });
    }
    if kind == RequestKind::FileChange {
        let changes = input["changes"].as_array().into_iter().flatten();
        let deleted = changes
            .filter(|change| change["kind"] == "delete")
            .filter_map(|change| change["path"].as_str().map(str::to_owned));
        let mut paths: Vec<String> = deleted.chain(in_nah(input)).collect();
        if input["kind"] == "delete" || removes(input) {
            if let Touches::Paths(touched) = touches(input) {
                paths.extend(touched);
            }
        }
        if !paths.is_empty() {
            return Some(Act::Delete { paths });
        }
    }
    let cwd = [
        "cwd",
        "Cwd",
        "workdir",
        "working_directory",
        "workingDirectory",
    ]
    .iter()
    .find_map(|key| raw[*key].as_str().or_else(|| input[*key].as_str()))
    .map(PathBuf::from)
    .filter(|cwd| cwd.is_absolute());
    let text = if tool == "manage_task" {
        // What is typed into a command that is still open.
        let typed = ["Input", "input"]
            .iter()
            .find_map(|key| raw[*key].as_str())?;
        typed.to_owned()
    } else {
        text_of(raw)?
    };
    // PowerShell's `\` only ever parts a path.
    let text = if tool.to_lowercase().contains("powershell") {
        text.replace('\\', "/")
    } else {
        text
    };
    Some(Act::Command { text, cwd })
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod trials;
