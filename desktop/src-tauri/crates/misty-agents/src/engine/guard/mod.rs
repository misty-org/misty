//! The guard: the last wall before an agent loses something for good.
//!
//! [`guard`] reads one step an agent is about to take and says to go on, or that a person has to say yes first. It
//! comes after permits, modes and saved answers, and none of them can answer for the person. It holds:
//!
//! - deleting outside the work folder, the whole work folder, or a folder of backups
//! - wiping a disk or a database
//! - Git steps that lose work: changes no commit has, commits no other branch has, forced pushes, deleted branches
//!
//! It stays quiet on everything else. Inside the work folder a plain delete goes on, and a Git step is held only
//! when something would really be lost, which it looks up.
//!
//! **What it can't see.** It reads commands, not what programs do:
//!
//! - Deletes in Python, Node or any other language, also in one line such as `python3 -c "os.remove(...)"`.
//! - Programs the agent writes or downloads and then runs, and what `make`, `npm run` or a test does inside.
//! - What a pipe brings from somewhere else, as in `curl ... | sh`.
//! - Scripts that are large, not written for a shell, or made by the same command in a way it can't follow. In a
//!   script it can read, a path in a variable it can't fill in goes on.
//! - SQL in a file, and databases deleted through a program it doesn't know.
//! - What a file held before it was written over.
//! - Text typed later into a shell that is open. Where an engine doesn't show that text, opening the shell is held.
//!
//! So it is a wall against accidents. Only the sandbox stops an agent that wants to get past it.

mod git;
mod shell;
mod walls;

pub mod gate;
pub mod link;

use std::path::{Path, PathBuf};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wall {
    DeletesOutside,
    WipesDisk,
    DropsData,
    LosesGitWork,
    RewritesRemote,
    DeletesBranchOrBackup,
    /// What is typed into an open shell is never shown to Misty.
    OpensShell,
}

/// A person has to say yes first, and why, in words they understand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hold {
    pub wall: Wall,
    pub why: String,
}

/// Where a run works.
#[derive(Clone, Debug, Default)]
pub struct Place {
    /// The first is the work folder. The others are open to the run too.
    pub folders: Vec<PathBuf>,
    /// What the run's programs find in their environment, over Misty's own.
    pub env: Vec<(String, String)>,
    /// The engine doesn't show what is typed into an open shell.
    pub typed_unseen: bool,
    /// Holds everything that could be a wall, and looks nothing up.
    strict: bool,
}

/// Whether this step may go on, or a person has to say yes to it first.
pub fn guard(act: &Act, place: &Place) -> Option<Hold> {
    match act {
        Act::Command { text, cwd } => walls::command(text, cwd.as_deref(), place),
        Act::Delete { paths } => walls::deletes(paths, place),
    }
}

/// Whether a step may turn out to be a wall. Nothing is looked up, so this can run anywhere.
pub fn may_hold(act: &Act) -> bool {
    let place = Place {
        strict: true,
        ..Place::default()
    };
    guard(act, &place).is_some()
}

fn text_of(input: &Value) -> Option<String> {
    ["command", "cmd", "CommandLine", "commandLine", "script"]
        .iter()
        .find_map(|key| match &input[*key] {
            Value::String(text) => Some(text.clone()),
            // A list of arguments, each quoted so that it stays one word.
            Value::Array(words) => Some(
                words
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|word| format!("'{}'", word.replace('\'', r"'\''")))
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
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

/// Reads a tool call of any engine. Nothing comes back for one that neither runs a command nor deletes a file.
pub fn act_of(kind: RequestKind, tool: &str, input: &Value) -> Option<Act> {
    use crate::engine::providers::acp::client_policy::{removes, touches, Touches};
    let raw = if input["rawInput"].is_object() {
        &input["rawInput"]
    } else {
        input
    };
    if tool == "apply_patch" && input["changes"].is_null() {
        let paths = patched(&text_of(raw)?);
        return (!paths.is_empty()).then_some(Act::Delete { paths });
    }
    if kind == RequestKind::FileChange {
        let changes = input["changes"].as_array().into_iter().flatten();
        let mut paths: Vec<String> = changes
            .filter(|change| change["kind"] == "delete")
            .filter_map(|change| change["path"].as_str().map(str::to_owned))
            .collect();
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

fn home_of(place: &Place) -> Option<PathBuf> {
    let given = place.env.iter().find(|(name, _)| name == "HOME");
    given
        .map(|(_, home)| PathBuf::from(home))
        .or_else(dirs::home_dir)
        .filter(|home| home.is_absolute() && home != Path::new("/"))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod trials;
