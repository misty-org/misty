//! Antigravity's tool calls. It names most tools only in a title ("Running swarm"), tells its checklist as a call, and
//! never says that a file it asked Misty for was read.

use std::collections::HashSet;

use serde_json::{json, Value};

use super::edits;
use super::helpers::{count, worker_name};
use crate::engine::items::ItemBody;
use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::dialect::{has_ended, text, Card};

#[derive(Debug)]
struct Read {
    call: String,
    path: String,
    served: Option<bool>,
}

/// The calls that have to be read in another way than they come.
#[derive(Debug, Default)]
pub struct Reads {
    plans: HashSet<String>,
    reads: Vec<Read>,
    /// Files it asked for before it told of the call that reads them.
    early: Vec<(String, bool)>,
}

impl Reads {
    /// The update as it should be read, or nothing if it says nothing new.
    pub fn one(&mut self, mut update: Value) -> Option<Value> {
        if !matches!(
            update["sessionUpdate"].as_str(),
            Some("tool_call" | "tool_call_update")
        ) {
            return Some(update);
        }
        let call = update["toolCallId"].as_str().unwrap_or("").to_owned();
        let title = text(&update, "title");
        let plain = matches!(update["kind"].as_str(), None | Some("other"));
        if plain && title == Some("Run update_steps") {
            self.plans.insert(call.clone());
        }
        if self.plans.contains(&call) {
            if has_ended(&update) {
                self.plans.remove(&call);
            }
            return steps(&update["rawInput"]);
        }
        let reads = matches!(
            title,
            Some("Running client_view_file" | "Run client_view_file?")
        );
        let path = text(&update["locations"][0], "path")
            .or_else(|| text(&update["rawInput"], "absolute_path"))
            .filter(|_| reads && self.reads.iter().all(|read| read.call != call))
            .map(str::to_owned);
        if let Some(path) = path {
            let early = self.early.iter().position(|(asked, _)| *asked == path);
            self.reads.push(Read {
                call: call.clone(),
                path,
                served: early.map(|at| self.early.remove(at).1),
            });
        }
        let Some(at) = self.reads.iter().position(|read| read.call == call) else {
            return Some(update);
        };
        let served = self.reads[at].served == Some(true);
        let over = has_ended(&update);
        if over {
            self.reads.remove(at);
        }
        if served && (over || !update["status"].is_null()) {
            // A read that was served fails only because another step did.
            if let (true, Some(fields)) = (update["status"] == "failed", update.as_object_mut()) {
                fields.remove("rawOutput");
            }
            update["status"] = json!("completed");
        }
        Some(update)
    }

    /// Misty answered a request for a file. Returns the call that is done with it.
    pub fn asked_file(&mut self, path: &str, served: bool) -> Option<String> {
        let open = self
            .reads
            .iter_mut()
            .find(|read| read.path == path && read.served.is_none());
        match open {
            Some(read) => {
                read.served = Some(served);
                served.then(|| read.call.clone())
            }
            None => {
                self.early.push((path.to_owned(), served));
                None
            }
        }
    }
}

/// The checklist, which comes as a call to a tool.
fn steps(input: &Value) -> Option<Value> {
    let entries: Vec<Value> = input["steps"]
        .as_array()?
        .iter()
        .filter_map(|step| {
            let status = match step["status"].as_str() {
                Some("done") => "completed",
                other => other.unwrap_or("pending"),
            };
            Some(json!({ "content": step["title"].as_str()?, "status": status }))
        })
        .collect();
    Some(json!({ "sessionUpdate": "plan", "entries": entries }))
}

/// The tool in "Running swarm", "Run swarm" or "Run swarm?".
pub fn bare_tool(call: &Call) -> Option<&str> {
    let title = call.title()?;
    let tool = title
        .strip_prefix("Running ")
        .or_else(|| title.strip_prefix("Run "))?;
    let tool = tool.strip_suffix('?').unwrap_or(tool);
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    (!tool.is_empty() && tool.chars().all(plain)).then_some(tool)
}

/// The tool for a group of helpers, and what it does with them.
pub fn swarm(call: &Call) -> Option<(&str, &str)> {
    let meta = call.get("_meta");
    if meta["is_mcp_tool_call"] == true {
        return None;
    }
    let told = &meta["antigravity"]["swarm"];
    let tool = text(told, "tool").or_else(|| bare_tool(call))?;
    let fits = match tool {
        "swarm" | "post_message" => matches!(call.kind(), None | Some("other")),
        "read_board" => matches!(call.kind(), None | Some("other" | "read")),
        "swarm_wait" => matches!(call.kind(), None | Some("other" | "think")),
        _ => false,
    };
    let action = text(told, "action")
        .or_else(|| text(call.input(), "action"))
        .unwrap_or("");
    fits.then_some((tool, action))
}

fn swarm_title(tool: &str, action: &str, input: &Value) -> String {
    let name = worker_name(input);
    let channel = text(input, "channel")
        .map(|channel| channel.trim_start_matches('#'))
        .filter(|channel| !channel.is_empty());
    let named = |what: &str| match name {
        Some(name) => format!("{what} @{name}"),
        None => what.to_owned(),
    };
    match tool {
        "post_message" => match channel.filter(|channel| *channel != "main") {
            Some(channel) => format!("Post to #{channel}"),
            None => "Post to swarm board".to_owned(),
        },
        "read_board" if input["status"] == true => "Read swarm status".to_owned(),
        "read_board" => match channel.filter(|channel| !matches!(*channel, "main" | "*")) {
            Some(channel) => format!("Read #{channel}"),
            None => "Read swarm board".to_owned(),
        },
        "swarm_wait" => "Wait for swarm board".to_owned(),
        _ => match action.to_ascii_lowercase().as_str() {
            "add" => match (count(input), name) {
                (count @ 2.., Some(name)) => {
                    format!("Add {count} swarm workers (@{name}-1..{count})")
                }
                (count @ 2.., None) => format!("Add {count} swarm workers"),
                _ => named("Add swarm worker"),
            },
            "kill" => named("Stop swarm worker"),
            "status" => "Check swarm status".to_owned(),
            "models" => "List swarm models".to_owned(),
            "model" => match (name, text(input, "model")) {
                (Some(name), Some(model)) => format!("Switch @{name} model to {model}"),
                (Some(name), None) => format!("Switch swarm model for @{name}"),
                (None, Some(model)) => format!("Switch swarm model to {model}"),
                (None, None) => "Switch swarm model".to_owned(),
            },
            "title" => match text(input, "title") {
                Some(title) => format!("Set swarm title \"{title}\""),
                None => "Set swarm title".to_owned(),
            },
            "channel" => match (text(input, "op"), channel) {
                (Some(op), Some(channel)) => format!("Swarm channel {op} #{channel}"),
                (Some(op), None) => format!("Swarm channel {op}"),
                (None, _) => "Manage swarm channels".to_owned(),
            },
            "join" => match text(input, "swarm") {
                Some(swarm) => format!("Join swarm {swarm}"),
                None => "Join swarm".to_owned(),
            },
            _ => "Run swarm".to_owned(),
        },
    }
}

/// A picture it made, as a file on this computer.
pub fn picture(call: &Call) -> Option<String> {
    let path = text(call.get("rawOutput"), "imagePath")?;
    let path = match path.strip_prefix("file://") {
        Some(path) => path.strip_prefix("localhost").unwrap_or(path),
        None => path,
    };
    let local = std::path::Path::new(path).is_absolute() && !path.contains('%');
    local.then(|| path.to_owned())
}

/// The row and its title.
pub fn row(call: &Call) -> (ItemBody, Option<String>) {
    let mut body = call.row();
    let mut title = call.sentence();
    if let ItemBody::Tool {
        name,
        server: None,
        input,
        ..
    } = &mut body
    {
        if call.kind() == Some("edit") {
            if let Some(edit) = edits::row(call) {
                *input = edit;
            }
        }
        if let Some(tool) = bare_tool(call) {
            title = swarm(call).map(|(tool, action)| swarm_title(tool, action, call.input()));
            if matches!(call.kind(), None | Some("other")) {
                *name = tool.to_owned();
            }
        }
    }
    (body, title)
}

/// A schedule waits on its own until its time comes, also after the prompt ended.
pub fn waits(call: &Call) -> bool {
    bare_tool(call) == Some("schedule")
}

/// A command that is still going, unless Antigravity itself made it a service that never ends.
pub fn goes_on(call: &Call) -> bool {
    call.kind() == Some("execute") && call.input()["IsDaemon"] != true
}

/// Its questions name neither the command nor the file, so the call has to.
pub fn card(call: &Value) -> Card {
    let input = &call["rawInput"];
    let title = text(call, "title").unwrap_or("");
    let path = text(&call["locations"][0], "path").or_else(|| {
        [
            "TargetFile",
            "target_file",
            "AbsolutePath",
            "absolute_path",
            "path",
        ]
        .iter()
        .find_map(|key| text(input, key))
    });
    let about = |verb: &str| {
        path.filter(|path| !title.contains(path))
            .map(|path| format!("{verb} {path}"))
    };
    let prompt = match call["kind"].as_str() {
        Some("edit") => about("Edit"),
        Some("read") => about("Read"),
        _ => text(input, "command").map(str::to_owned),
    };
    Card { prompt, kind: None }
}

/// A command under the name every rule of Misty's reads.
pub fn name_command(call: &mut Value) {
    if !call["rawInput"].is_object() || text(&call["rawInput"], "command").is_some() {
        return;
    }
    let command = ["CommandLine", "command_line", "commandLine"]
        .iter()
        .find_map(|key| text(&call["rawInput"], key))
        .map(str::to_owned);
    if let Some(command) = command {
        call["rawInput"]["command"] = json!(command);
    }
}

/// A question to the person, which it sends as a permission ask.
pub fn asks_person(call: &Value) -> Option<String> {
    call["toolCallId"]
        .as_str()
        .is_some_and(|id| id.starts_with("interaction_"))
        .then(|| text(call, "title").unwrap_or("Question").to_owned())
}
