//! What Pi says while it works, as the steps Misty shows.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use base64::Engine as _;
use misty_core::files::fs;
use serde_json::{json, Value};

use crate::engine::approvals::may_steer_or_stop;
use crate::engine::harness::{SteerError, SteerInput};
use crate::engine::ids::{native_key, ItemId, NativeRef, ThreadId, TurnId};
use crate::engine::items::{
    FileChangeDetail, FileChangeKind, InputIntent, Item, ItemBody, ItemStatus, NoticeLevel,
    COMMAND_OUTPUT_CAP,
};
use crate::engine::output::{
    DeltaField, EngineOutput, Failure, FailureClass, ItemDelta, Retry, SteerStatus, TerminalOutcome,
};
use crate::engine::providers::jsonl::translate::{State, TurnState};
use crate::engine::redact::{clip, keep_tail};

const MOST_PICTURES: usize = 4;
const MOST_PICTURE_BYTES: usize = 8 * 1024 * 1024;
const MOST_PROGRESS: usize = 200;
const MOST_RESULT: usize = 10_000;
const MOST_NOTICE: usize = 4_000;
const MOST_REASON: usize = 1_000;
/// Why Pi takes no message right now, in its own words.
const COMPACTING: &str = "Cannot submit a prompt while compaction is in progress";

/// What a turn keeps while Pi works on it, besides its text, tools and cards.
#[derive(Default)]
pub(crate) struct PiTurn {
    /// The name and input of each open edit, for the row that says why it failed.
    pub(crate) edits: HashMap<String, (String, Value)>,
    /// How much of each command's output was already shown.
    pub(crate) shown: HashMap<String, u64>,
    /// Calls made by another call. Only these can go on after the turn.
    pub(crate) nested: HashSet<String>,
    pub(crate) helpers: HashMap<String, Vec<Helper>>,
    pub(crate) compaction: Option<Item>,
    pub(crate) retry: Option<Item>,
    pub(crate) text_at: Option<u64>,
    pub(crate) reasoning_at: Option<u64>,
    /// Pi has read the turn's own message, so the next one it reads is a steer.
    pub(crate) prompt_read: bool,
    pub(crate) steers: Vec<Steer>,
    /// The line that gave Pi the turn's own message, and whether Pi has yet to take it.
    prompt: String,
    waits: bool,
    /// The person asked only for a shorter chat.
    compacts: bool,
    compact_cancelled: bool,
}

pub(crate) struct Helper {
    pub(crate) key: String,
    pub(crate) item: Item,
}

pub(crate) struct Steer {
    client: String,
    text: String,
    sender: String,
    item: Option<ItemId>,
    read: bool,
}

#[derive(Clone, Copy)]
enum Part {
    Text,
    Reasoning,
}

/// The words in a Pi result or message.
fn text_of(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_owned();
    }
    match &value["content"] {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

pub(crate) fn some_text(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

fn body_of(name: &str, args: &Value) -> ItemBody {
    match name {
        "bash" | "powershell" => {
            if let Some(command) = some_text(&args["command"]).or_else(|| some_text(&args["cmd"])) {
                return ItemBody::Command {
                    command,
                    cwd: some_text(&args["cwd"]),
                    output: None,
                    output_truncated: false,
                    exit_code: None,
                    failed_output: false,
                };
            }
        }
        "edit" | "write" => {
            let path = some_text(&args["path"]).or_else(|| some_text(&args["file_path"]));
            if let Some(path) = path {
                let kind = if name == "edit" {
                    FileChangeKind::Update
                } else {
                    FileChangeKind::Unknown
                };
                return ItemBody::FileChange {
                    path: path.clone(),
                    changes: vec![FileChangeDetail {
                        path,
                        kind,
                        move_to: None,
                        diff: None,
                    }],
                    additions: None,
                    deletions: None,
                    diff: None,
                };
            }
        }
        _ => {}
    }
    ItemBody::Tool {
        name: name.to_owned(),
        server: None,
        input: args.clone(),
        output: None,
        pictures: Vec::new(),
    }
}

/// The lines a diff adds and removes, without its file headers.
fn diff_counts(diff: &str) -> (u32, u32) {
    let mut inside = false;
    let (mut added, mut removed) = (0, 0);
    for line in diff.lines() {
        if line.starts_with("@@") {
            inside = true;
        } else if line.starts_with("diff ") {
            inside = false;
        } else if inside && line.starts_with('+') {
            added += 1;
        } else if inside && line.starts_with('-') {
            removed += 1;
        }
    }
    (added, removed)
}

/// Pi doesn't say what a written file held before, so all of it is new.
fn written(content: &str) -> Option<String> {
    let count = content.lines().count();
    if count == 0 {
        return None;
    }
    let mut diff = format!("@@ -0,0 +1,{count} @@\n");
    for line in content.lines() {
        diff.push('+');
        diff.push_str(line);
        diff.push('\n');
    }
    Some(diff)
}

/// What a running command printed since the last time. Pi sends the end of its whole output each time.
pub(crate) fn fresh_output(
    shown: &mut HashMap<String, u64>,
    call: &str,
    partial: &Value,
) -> Option<String> {
    let text = text_of(partial);
    let total = partial["details"]["truncation"]["totalBytes"]
        .as_u64()
        .unwrap_or(text.len() as u64);
    let before = shown.entry(call.to_owned()).or_insert(0);
    if total <= *before {
        return None;
    }
    let fresh = usize::try_from(total - *before).unwrap_or(usize::MAX);
    *before = total;
    let (chunk, _) = keep_tail(&text, fresh);
    (!chunk.is_empty()).then(|| chunk.to_owned())
}

/// Fills in how a command ended, and says whether it failed.
pub(crate) fn end_command(body: &mut ItemBody, result: &Value, is_error: bool) -> bool {
    let ItemBody::Command {
        output,
        output_truncated,
        exit_code,
        failed_output,
        ..
    } = body
    else {
        return is_error;
    };
    let text = text_of(result);
    let code = result["structuredContent"]["exit_code"]
        .as_i64()
        .or_else(|| result["details"]["exitCode"].as_i64())
        .or_else(|| {
            let (_, said) = text
                .rsplit_once("Command exited with code ")
                .filter(|_| is_error)?;
            said.trim().parse().ok()
        })
        .and_then(|code| i32::try_from(code).ok());
    let failed = is_error || code.is_some_and(|code| code != 0);
    *exit_code = code;
    *failed_output = failed;
    if !text.is_empty() {
        let (tail, cut) = keep_tail(&text, COMMAND_OUTPUT_CAP);
        *output = Some(tail.to_owned());
        *output_truncated = cut || result["details"]["truncation"]["truncated"] == true;
    }
    failed
}

pub(crate) fn ended(failed: bool, stopped: bool) -> ItemStatus {
    match (failed, stopped) {
        (false, _) => ItemStatus::Completed,
        (true, true) => ItemStatus::Interrupted,
        (true, false) => ItemStatus::Failed,
    }
}

fn output_of(result: &Value, text: &str, failed: bool) -> Option<Value> {
    if failed {
        return Some(json!({ "isError": true, "content": text }));
    }
    if !text.is_empty() {
        return Some(json!(text));
    }
    match result {
        Value::Null => None,
        _ if !result["structuredContent"].is_null() => Some(result["structuredContent"].clone()),
        _ if result["content"].is_array() => None,
        _ => Some(result.clone()),
    }
}

/// Keeps a result's pictures where Misty's windows can show them.
fn kept_pictures(folder: Option<&Path>, turn: &TurnId, call: &str, result: &Value) -> Vec<String> {
    let Some(folder) = folder else {
        return Vec::new();
    };
    let folder = folder.join(format!("pi-{}", native_key(turn.as_str())));
    result["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "image")
        .take(MOST_PICTURES)
        .enumerate()
        .filter_map(|(index, block)| {
            let ending = match block["mimeType"].as_str()? {
                "image/png" => "png",
                "image/jpeg" | "image/jpg" => "jpg",
                "image/gif" => "gif",
                "image/webp" => "webp",
                _ => return None,
            };
            let data = block["data"].as_str()?;
            if data.len() > MOST_PICTURE_BYTES / 3 * 4 + 8 {
                return None;
            }
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(data)
                .ok()
                .filter(|bytes| !bytes.is_empty())?;
            fs::create_dir_all(&folder).ok()?;
            let path = folder.join(format!("{}-{index}.{ending}", native_key(call)));
            fs::write(&path, &bytes).ok()?;
            Some(path.to_string_lossy().into_owned())
        })
        .collect()
}

/// The last thing a helper said.
fn said_by(helper: &Value) -> Option<String> {
    helper["messages"]
        .as_array()?
        .iter()
        .rev()
        .filter(|message| message["role"] == "assistant")
        .map(text_of)
        .find(|text| !text.trim().is_empty())
}

pub(crate) fn helper_title(agent: Option<String>, task: &str) -> Option<String> {
    let line = task.lines().next().unwrap_or("").trim();
    let title = match agent {
        Some(agent) if line.is_empty() => agent,
        Some(agent) => format!("{agent}: {line}"),
        None => line.to_owned(),
    };
    Some(clip(&title, MOST_PROGRESS)).filter(|title| !title.is_empty())
}

fn extension_name(path: &str) -> String {
    let path = Path::new(path);
    let named = match path.file_stem().and_then(|stem| stem.to_str()) {
        Some("index") => path.parent().and_then(Path::file_name),
        _ => path.file_stem(),
    };
    named
        .and_then(|name| name.to_str())
        .unwrap_or("unknown")
        .to_owned()
}

impl TurnState {
    pub(crate) fn begin_item(
        &mut self,
        thread: &ThreadId,
        kind: &str,
        key: Option<&str>,
        body: ItemBody,
        now_ms: i64,
    ) -> Item {
        let ordinal = self.alloc_ordinal();
        let id = match key {
            Some(key) => format!("{}:{kind}:{key}", self.id),
            None => format!("{}:{kind}:{ordinal}", self.id),
        };
        let mut item = Item::new(
            ItemId::from(id),
            thread.clone(),
            self.id.clone(),
            ordinal,
            body,
        );
        item.started_at_ms = Some(now_ms);
        item
    }

    /// Adds a helper under its call, and says where it is in the list.
    pub(crate) fn begin_helper(
        &mut self,
        thread: &ThreadId,
        call: &str,
        key: &str,
        agent: Option<String>,
        task: &str,
        now_ms: i64,
    ) -> usize {
        let id = format!("{call}:{key}");
        let body = ItemBody::Subagent {
            subagent_id: id.clone(),
            prompt: task.to_owned(),
            progress: None,
            result: None,
        };
        let mut item = self.begin_item(thread, "helper", Some(&id), body, now_ms);
        item.title = helper_title(agent, task);
        let helpers = self.pi.helpers.entry(call.to_owned()).or_default();
        // The first one stands for the call, so the call has no second row.
        let native = if helpers.is_empty() {
            call.to_owned()
        } else {
            id
        };
        item.native = Some(NativeRef::Strong(native));
        helpers.push(Helper {
            key: key.to_owned(),
            item,
        });
        helpers.len() - 1
    }

    /// The helpers a `subagent` call reports. `end` is how the call itself ended, once it has.
    fn show_helpers(
        &mut self,
        thread: &ThreadId,
        call: &str,
        result: &Value,
        end: Option<ItemStatus>,
        now_ms: i64,
    ) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        let found = result["details"]["results"].as_array();
        for (index, found) in found.into_iter().flatten().enumerate() {
            let agent = some_text(&found["agent"]);
            let task = found["task"].as_str().unwrap_or("");
            if agent.is_none() && task.is_empty() {
                continue;
            }
            let key = found["step"].as_u64().unwrap_or(index as u64).to_string();
            let known = self
                .pi
                .helpers
                .get(call)
                .and_then(|helpers| helpers.iter().position(|helper| helper.key == key));
            let at =
                known.unwrap_or_else(|| self.begin_helper(thread, call, &key, agent, task, now_ms));
            let Some(helper) = self
                .pi
                .helpers
                .get_mut(call)
                .and_then(|helpers| helpers.get_mut(at))
                .filter(|helper| !helper.item.status.is_terminal())
            else {
                continue;
            };
            let finished = found["finished"] == true;
            let said = said_by(found);
            if end.is_none() && !finished {
                let ItemBody::Subagent { progress, .. } = &mut helper.item.body else {
                    continue;
                };
                let now_at = said.map(|text| clip(&text, MOST_PROGRESS));
                let changed = now_at.is_some() && *progress != now_at;
                if changed {
                    *progress = now_at;
                }
                if changed || known.is_none() {
                    out.push(EngineOutput::upserted(&helper.item));
                }
                continue;
            }
            let code = found["exitCode"].as_i64().unwrap_or(0);
            let status = if found["stopReason"] == "aborted" {
                ItemStatus::Interrupted
            } else if found["stopReason"] == "error" || code != 0 {
                ItemStatus::Failed
            } else {
                ItemStatus::Completed
            };
            let told = if status == ItemStatus::Completed {
                said
            } else {
                some_text(&found["errorMessage"])
                    .or_else(|| some_text(&found["stderr"]))
                    .or(said)
            };
            if let ItemBody::Subagent { result, .. } = &mut helper.item.body {
                *result = told.map(|text| clip(&text, MOST_RESULT));
            }
            helper.item.finish(status, now_ms);
            out.push(EngineOutput::upserted(&helper.item));
        }
        if let Some(status) = end {
            let text = text_of(result);
            for helper in self.pi.helpers.get_mut(call).into_iter().flatten() {
                if helper.item.status.is_terminal() {
                    continue;
                }
                if let ItemBody::Subagent { result, .. } = &mut helper.item.body {
                    if !text.is_empty() {
                        *result = Some(clip(&text, MOST_RESULT));
                    }
                }
                helper.item.finish(status, now_ms);
                out.push(EngineOutput::upserted(&helper.item));
            }
        }
        out
    }

    fn show_steer(&mut self, thread: &ThreadId, at: usize, now_ms: i64) -> Vec<EngineOutput> {
        let steer = &self.pi.steers[at];
        let native = NativeRef::Strong(steer.client.clone());
        let status = if steer.read {
            SteerStatus::Completed
        } else {
            SteerStatus::Pending
        };
        let body = ItemBody::UserMessage {
            text: steer.text.clone(),
            attachments: Vec::new(),
            intent: InputIntent::Steer,
            sender: Some(steer.sender.clone()),
        };
        let mut item = self.begin_item(thread, "steer", None, body, now_ms);
        item.native = Some(native);
        item.finish(ItemStatus::Completed, now_ms);
        self.pi.steers[at].item = Some(item.id.clone());
        vec![
            EngineOutput::upserted(&item),
            EngineOutput::SteerUpdated {
                message_item: item.id,
                status,
            },
        ]
    }

    /// Closes what Pi left open when its turn ends.
    pub(crate) fn end_pi(
        &mut self,
        thread: &ThreadId,
        outcome: ItemStatus,
        now_ms: i64,
    ) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        let pi = &mut self.pi;
        let helpers = pi.helpers.values_mut().flatten();
        let steps = pi
            .compaction
            .iter_mut()
            .chain(pi.retry.iter_mut())
            .chain(helpers.map(|helper| &mut helper.item));
        for item in steps {
            if item.settle(outcome, now_ms) {
                out.push(EngineOutput::upserted(item));
            }
        }
        for at in 0..self.pi.steers.len() {
            let steer = &self.pi.steers[at];
            match (steer.read, steer.item.clone()) {
                (true, None) => out.extend(self.show_steer(thread, at, now_ms)),
                (false, Some(message_item)) => out.push(EngineOutput::SteerUpdated {
                    message_item,
                    status: if outcome == ItemStatus::Completed {
                        SteerStatus::Completed
                    } else {
                        SteerStatus::Cancelled
                    },
                }),
                _ => {}
            }
        }
        out
    }
}

impl State {
    pub(crate) fn pi_turn(&mut self) -> Option<&mut TurnState> {
        self.turn.as_mut().filter(|turn| !turn.terminal_sent)
    }

    pub(crate) fn pi_tool_start(&mut self, value: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let thread = self.thread.clone();
        let Some(turn) = self.pi_turn() else {
            return Vec::new();
        };
        let name = value["toolName"].as_str().unwrap_or("tool");
        let args = value.get("args").cloned().unwrap_or_else(|| json!({}));
        let key = match value["toolCallId"].as_str().filter(|id| !id.is_empty()) {
            Some(id) => id.to_owned(),
            None => format!("tool-{}", turn.next_ordinal),
        };
        let body = body_of(name, &args);
        if matches!(body, ItemBody::FileChange { .. }) {
            turn.pi.edits.insert(key.clone(), (name.to_owned(), args));
        }
        let caller = value["parentToolCallId"].as_str();
        if caller.is_some() {
            turn.pi.nested.insert(key.clone());
        }
        // Only a helper's row shows the steps under it.
        let parent = caller
            .and_then(|caller| turn.pi.helpers.get(caller))
            .filter(|helpers| helpers.len() == 1)
            .map(|helpers| helpers[0].item.id.clone());
        let mut item = turn.begin_item(&thread, "tool", Some(&key), body, now_ms);
        item.parent_id = parent;
        item.native = Some(NativeRef::Strong(key.clone()));
        let out = vec![EngineOutput::upserted(&item)];
        turn.tools.insert(key, item);
        out
    }

    pub(crate) fn pi_tool_update(&mut self, value: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let call = value["toolCallId"].as_str().unwrap_or("");
        let partial = &value["partialResult"];
        if let Some(out) = self.pi_outlived_output(call, partial) {
            return out;
        }
        let thread = self.thread.clone();
        let Some(turn) = self.pi_turn() else {
            return Vec::new();
        };
        if value["toolName"] == "subagent" {
            return turn.show_helpers(&thread, call, partial, None, now_ms);
        }
        let Some(item) = turn.tools.get_mut(call).filter(|item| {
            !item.status.is_terminal() && matches!(item.body, ItemBody::Command { .. })
        }) else {
            return Vec::new();
        };
        let Some(chunk) = fresh_output(&mut turn.pi.shown, call, partial) else {
            return Vec::new();
        };
        item.push_output(&chunk);
        vec![EngineOutput::ItemDelta(ItemDelta {
            item_id: item.id.clone(),
            field: DeltaField::Output,
            chunk,
        })]
    }

    pub(crate) fn pi_tool_end(&mut self, value: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let call = value["toolCallId"].as_str().unwrap_or("");
        let result = &value["result"];
        let is_error = value["isError"] == true;
        if let Some(out) = self.pi_outlived_end(call, result, is_error, now_ms) {
            return out;
        }
        let thread = self.thread.clone();
        let folder = self.pictures.clone();
        let stopped = self.stopped;
        let Some(turn) = self.pi_turn() else {
            return Vec::new();
        };
        let turn_id = turn.id.clone();
        let edit = turn.pi.edits.remove(call);
        let Some(item) = turn.tools.get_mut(call) else {
            return Vec::new();
        };
        let text = text_of(result);
        let mut failed = is_error;
        let mut instead = None;
        let mut asked = None;
        match &mut item.body {
            body @ ItemBody::Command { .. } => failed = end_command(body, result, is_error),
            // A changed file has no place for the reason, so a plain step tells it.
            ItemBody::FileChange { .. } if failed => {
                instead = edit
                    .filter(|_| !stopped)
                    .map(|(name, input)| ItemBody::Tool {
                        name,
                        server: None,
                        input,
                        output: output_of(result, &text, true),
                        pictures: Vec::new(),
                    });
            }
            ItemBody::FileChange {
                changes,
                additions,
                deletions,
                diff,
                ..
            } => {
                let patch = some_text(&result["details"]["patch"]).or_else(|| {
                    let (_, input) = edit.as_ref()?;
                    written(input["content"].as_str()?)
                });
                if let Some(patch) = patch {
                    let (added, removed) = diff_counts(&patch);
                    *additions = Some(added);
                    *deletions = Some(removed);
                    if let Some(change) = changes.first_mut() {
                        if patch.starts_with("--- /dev/null") {
                            change.kind = FileChangeKind::Add;
                        }
                        change.diff = Some(patch.clone());
                    }
                    *diff = Some(patch);
                }
            }
            ItemBody::Tool {
                name,
                input,
                output,
                pictures,
                ..
            } => {
                asked = (name.as_str() == "subagent").then(|| input.clone());
                *output = output_of(result, &text, failed);
                *pictures = kept_pictures(folder.as_deref(), &turn_id, call, result);
            }
            _ => {}
        }
        if let Some(body) = instead {
            item.body = body;
        }
        let status = ended(failed, stopped);
        item.finish(status, now_ms);
        let mut out = vec![EngineOutput::upserted(item)];
        turn.pi.shown.remove(call);
        let Some(asked) = asked else {
            return out;
        };
        out.extend(turn.show_helpers(&thread, call, result, Some(status), now_ms));
        let goes_on = result["details"]["asyncId"]
            .as_str()
            .filter(|_| !failed && !turn.pi.helpers.contains_key(call));
        if let Some(run) = goes_on {
            out.extend(self.pi_run_started(run, call, &asked, now_ms));
        }
        out
    }

    pub(crate) fn pi_message_update(&mut self, value: &Value, now_ms: i64) -> Vec<EngineOutput> {
        // Pi says that a retry worked only after the message, but text already shows it.
        let mut out = self.pi_retry_over(ItemStatus::Completed, now_ms);
        let event = &value["assistantMessageEvent"];
        let at = event["contentIndex"].as_u64();
        let delta = event["delta"].as_str().unwrap_or("");
        let content = event["content"]
            .as_str()
            .or_else(|| event["thinking"].as_str());
        match event["type"].as_str().unwrap_or("") {
            "text_start" => out.extend(self.pi_part_at(Part::Text, at, true, now_ms)),
            "text_delta" => {
                out.extend(self.pi_part_at(Part::Text, at, false, now_ms));
                out.extend(self.append_assistant_delta(delta, now_ms));
            }
            "text_end" => out.extend(self.pi_part_end(Part::Text, at, content, now_ms)),
            "thinking_start" => out.extend(self.pi_part_at(Part::Reasoning, at, true, now_ms)),
            "thinking_delta" => {
                out.extend(self.pi_part_at(Part::Reasoning, at, false, now_ms));
                out.extend(self.append_reasoning_delta(delta, now_ms));
            }
            "thinking_end" => out.extend(self.pi_part_end(Part::Reasoning, at, content, now_ms)),
            _ => {}
        }
        if let Some(used) = value["usage"]["totalTokens"].as_u64() {
            out.extend(self.pi_context(used));
        }
        out
    }

    /// Gets ready for the part at `at`. One that starts over loses what it had, and another one closes it.
    fn pi_part_at(
        &mut self,
        part: Part,
        at: Option<u64>,
        starts: bool,
        now_ms: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.pi_turn() else {
            return Vec::new();
        };
        let (slot, open_at) = match part {
            Part::Text => (&mut turn.assistant_item, &mut turn.pi.text_at),
            Part::Reasoning => (&mut turn.reasoning_item, &mut turn.pi.reasoning_at),
        };
        let same = at.is_none() || open_at.is_none() || *open_at == at;
        if at.is_some() {
            *open_at = at;
        }
        let Some(item) = slot.as_mut() else {
            return Vec::new();
        };
        if !same {
            item.settle(ItemStatus::Completed, now_ms);
            let out = vec![EngineOutput::upserted(item)];
            *slot = None;
            return out;
        }
        if !starts || at.is_none() {
            return Vec::new();
        }
        if let ItemBody::AssistantMessage { text, .. } | ItemBody::Reasoning { text, .. } =
            &mut item.body
        {
            text.clear();
        }
        vec![EngineOutput::upserted(item)]
    }

    /// Closes a part with the text Pi settled on.
    fn pi_part_end(
        &mut self,
        part: Part,
        at: Option<u64>,
        content: Option<&str>,
        now_ms: i64,
    ) -> Vec<EngineOutput> {
        let content = content.filter(|text| !text.trim().is_empty());
        let mut out = self.pi_part_at(part, at, false, now_ms);
        let is_open = self.pi_turn().is_some_and(|turn| match part {
            Part::Text => turn.assistant_item.is_some(),
            Part::Reasoning => turn.reasoning_item.is_some(),
        });
        if !is_open {
            let text = content.unwrap_or("");
            out.extend(match part {
                Part::Text => self.append_assistant_delta(text, now_ms),
                Part::Reasoning => self.append_reasoning_delta(text, now_ms),
            });
        }
        let Some(turn) = self.pi_turn() else {
            return Vec::new();
        };
        let item = match part {
            Part::Text => {
                turn.pi.text_at = None;
                turn.assistant_item.take()
            }
            Part::Reasoning => {
                turn.pi.reasoning_at = None;
                turn.reasoning_item.take()
            }
        };
        if let Some(mut item) = item {
            if let ItemBody::AssistantMessage { text, .. } | ItemBody::Reasoning { text, .. } =
                &mut item.body
            {
                if let Some(last) = content.filter(|last| *last != text.as_str()) {
                    *text = last.to_owned();
                }
            }
            item.settle(ItemStatus::Completed, now_ms);
            out.push(EngineOutput::upserted(&item));
        }
        out
    }

    /// Notes how much of the model's context is in use.
    fn pi_context(&mut self, used: u64) -> Vec<EngineOutput> {
        let window = self.context_window;
        let Some(turn) = self.pi_turn() else {
            return Vec::new();
        };
        if used == 0 || turn.usage.context_used == Some(used) {
            return Vec::new();
        }
        turn.usage.context_used = Some(used);
        turn.usage.context_window = window;
        vec![EngineOutput::UsageUpdated(turn.usage)]
    }

    pub(crate) fn pi_compaction_start(&mut self, now_ms: i64) -> Vec<EngineOutput> {
        let thread = self.thread.clone();
        let Some(turn) = self.pi_turn() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(mut open) = turn.pi.compaction.take() {
            open.settle(ItemStatus::Cancelled, now_ms);
            out.push(EngineOutput::upserted(&open));
        }
        let body = ItemBody::Compaction {
            before_tokens: None,
            after_tokens: None,
            summary: None,
        };
        let item = turn.begin_item(&thread, "compaction", None, body, now_ms);
        out.push(EngineOutput::upserted(&item));
        turn.pi.compaction = Some(item);
        out
    }

    pub(crate) fn pi_compaction_end(&mut self, value: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let thread = self.thread.clone();
        let Some(turn) = self.pi_turn() else {
            return Vec::new();
        };
        if value["willRetry"] == true {
            turn.failure = None;
        }
        turn.pi.compact_cancelled = value["aborted"] == true;
        let result = &value["result"];
        let after = result["estimatedTokensAfter"].as_u64();
        let status = if result.is_object() {
            ItemStatus::Completed
        } else if value["aborted"] == true {
            ItemStatus::Cancelled
        } else {
            ItemStatus::Failed
        };
        let summary = if status == ItemStatus::Completed {
            some_text(&result["summary"])
        } else {
            some_text(&value["errorMessage"]).map(|why| clip(&why, MOST_REASON))
        };
        let body = ItemBody::Compaction {
            before_tokens: result["tokensBefore"].as_u64(),
            after_tokens: after,
            summary,
        };
        let mut item = match turn.pi.compaction.take() {
            Some(mut item) => {
                item.body = body;
                item
            }
            None => turn.begin_item(&thread, "compaction", None, body, now_ms),
        };
        item.finish(status, now_ms);
        let mut out = vec![EngineOutput::upserted(&item)];
        if let Some(after) = after {
            out.extend(self.pi_context(after));
        }
        out
    }

    /// One row tells about every try, however many there are.
    pub(crate) fn pi_retry_start(&mut self, value: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let thread = self.thread.clone();
        let Some(turn) = self.pi_turn() else {
            return Vec::new();
        };
        let count = |key: &str| {
            value[key]
                .as_u64()
                .and_then(|count| u32::try_from(count).ok())
        };
        let message = some_text(&value["errorMessage"])
            .unwrap_or_else(|| "Pi couldn't get an answer from the model.".to_owned());
        let body = ItemBody::Error {
            failure: Failure {
                retryable: Some(true),
                ..Failure::new(FailureClass::ProviderError, &message)
            },
            retry: Some(Retry {
                attempt: count("attempt").unwrap_or(1),
                max_attempts: count("maxAttempts"),
                at_ms: value["delayMs"]
                    .as_i64()
                    .map(|wait| now_ms.saturating_add(wait)),
            }),
        };
        let item = match turn.pi.retry.take() {
            Some(mut item) => {
                item.body = body;
                item
            }
            None => turn.begin_item(&thread, "retry", None, body, now_ms),
        };
        let out = vec![EngineOutput::upserted(&item)];
        turn.pi.retry = Some(item);
        out
    }

    pub(crate) fn pi_retry_end(&mut self, value: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let recovered = value["success"] == true;
        if let Some(turn) = self.pi_turn() {
            turn.failure = (!recovered).then(|| {
                some_text(&value["finalError"])
                    .unwrap_or_else(|| "Pi tried again and still got no answer.".to_owned())
            });
            let row = turn.pi.retry.as_mut().map(|item| &mut item.body);
            if let (Some(why), Some(ItemBody::Error { failure, .. })) = (&turn.failure, row) {
                *failure = Failure::new(FailureClass::ProviderError, why);
            }
        }
        self.pi_retry_over(ended(!recovered, false), now_ms)
    }

    fn pi_retry_over(&mut self, status: ItemStatus, now_ms: i64) -> Vec<EngineOutput> {
        let Some(mut item) = self.pi_turn().and_then(|turn| turn.pi.retry.take()) else {
            return Vec::new();
        };
        item.finish(status, now_ms);
        vec![EngineOutput::upserted(&item)]
    }

    /// Extensions also tell something after the turn that caused it. It belongs to that turn.
    pub(crate) fn pi_notice(
        &mut self,
        level: NoticeLevel,
        message: &str,
        now_ms: i64,
    ) -> Vec<EngineOutput> {
        let thread = self.thread.clone();
        let message = clip(message.trim(), MOST_NOTICE);
        if message.is_empty() {
            return Vec::new();
        }
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let body = ItemBody::Notice { level, message };
        let mut item = turn.begin_item(&thread, "notice", None, body, now_ms);
        item.finish(ItemStatus::Completed, now_ms);
        vec![EngineOutput::upserted(&item)]
    }

    /// A message an extension put in the chat.
    pub(crate) fn pi_custom_message(&mut self, message: &Value, now_ms: i64) -> Vec<EngineOutput> {
        if message["display"] != true {
            return Vec::new();
        }
        self.pi_notice(NoticeLevel::Info, &text_of(message), now_ms)
    }

    pub(crate) fn pi_extension_error(&mut self, value: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let name = extension_name(value["extensionPath"].as_str().unwrap_or(""));
        let during = value["event"].as_str().unwrap_or("its work");
        let why = value["error"].as_str().unwrap_or("It gave no reason.");
        let message = format!("Pi's extension {name} failed during {during}: {why}");
        self.pi_notice(NoticeLevel::Warning, &message, now_ms)
    }

    /// Pi read a message from the person: first the turn's own, then each steer.
    pub(crate) fn pi_message_start(&mut self, message: &Value) -> Vec<EngineOutput> {
        if message["role"] != "user" {
            return Vec::new();
        }
        let Some(turn) = self.pi_turn() else {
            return Vec::new();
        };
        if !turn.pi.prompt_read {
            turn.pi.prompt_read = true;
            return Vec::new();
        }
        let text = text_of(message);
        let steers = &mut turn.pi.steers;
        let at = steers
            .iter()
            .position(|steer| !steer.read && steer.text.trim() == text.trim())
            .or_else(|| steers.iter().position(|steer| !steer.read));
        let Some(at) = at else {
            return Vec::new();
        };
        steers[at].read = true;
        match steers[at].item.clone() {
            Some(message_item) => vec![EngineOutput::SteerUpdated {
                message_item,
                status: SteerStatus::Completed,
            }],
            None => Vec::new(),
        }
    }

    /// Notes a steer before Pi gets it, so it is known however fast Pi reads it.
    pub fn pi_steer(&mut self, input: &SteerInput) -> Result<(), SteerError> {
        if self.stopped {
            return Err(SteerError::NotActive);
        }
        let turn = self
            .pi_turn()
            .filter(|turn| turn.id == input.turn)
            .ok_or(SteerError::NotActive)?;
        let declined =
            if !may_steer_or_stop(turn.record.sender.as_deref().unwrap_or(""), &input.sender) {
                Some("Only the person who sent this turn can steer it.")
            } else if input.text.trim_start().starts_with('/') {
                Some("A command needs a turn of its own.")
            } else if !turn.pi.prompt_read {
                Some("Pi hasn't started on this turn yet.")
            } else {
                None
            };
        if let Some(why) = declined {
            return Err(SteerError::Declined(why.to_owned()));
        }
        turn.pi.steers.push(Steer {
            client: input.client_message_id.clone(),
            text: input.text.clone(),
            sender: input.sender.clone(),
            item: None,
            read: false,
        });
        Ok(())
    }

    /// Shows a steer Pi took. `None` when its turn ended without it.
    pub fn pi_steer_taken(
        &mut self,
        id: &TurnId,
        client: &str,
        now_ms: i64,
    ) -> Option<Vec<EngineOutput>> {
        let thread = self.thread.clone();
        let turn = self.turn.as_mut().filter(|turn| turn.id == *id)?;
        let at = turn
            .pi
            .steers
            .iter()
            .position(|steer| steer.client == client)?;
        if turn.pi.steers[at].item.is_some() {
            return Some(Vec::new());
        }
        if turn.terminal_sent {
            return None;
        }
        Some(turn.show_steer(&thread, at, now_ms))
    }

    pub fn pi_steer_refused(&mut self, client: &str) {
        if let Some(turn) = self.turn.as_mut() {
            turn.pi.steers.retain(|steer| steer.client != client);
        }
    }

    /// Says which messages a stop took from Pi before it read them. `left` is what Pi gave back.
    pub fn pi_unread(&mut self, left: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let texts: Vec<String> = ["steering", "followUp"]
            .iter()
            .flat_map(|key| left[*key].as_array().into_iter().flatten())
            .filter_map(some_text)
            .collect();
        if texts.is_empty() || self.pi_turn().is_none() {
            return Vec::new();
        }
        let words = format!("Pi stopped before it read this:\n\n{}", texts.join("\n\n"));
        self.pi_notice(NoticeLevel::Warning, &words, now_ms)
    }

    /// The line that gives Pi the turn's own message. Pi has a command of its own for a shorter chat.
    pub fn pi_prompt(&mut self, text: &str, images: Vec<Value>) -> String {
        let compact = text
            .trim()
            .strip_prefix("/compact")
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
        let line = match compact.map(str::trim) {
            Some("") => json!({ "type": "compact" }),
            Some(words) => json!({ "type": "compact", "customInstructions": words }),
            None if images.is_empty() => json!({ "type": "prompt", "message": text }),
            None => json!({ "type": "prompt", "message": text, "images": images }),
        }
        .to_string();
        if let Some(turn) = self.pi_turn() {
            turn.pi.compacts = compact.is_some();
            turn.pi.prompt.clone_from(&line);
        }
        line
    }

    /// Whether Pi refused the turn's message only because it is making the chat shorter. It gets it again after that.
    pub fn pi_prompt_waits(&mut self, value: &Value) -> bool {
        let busy = value["type"] == "response"
            && value["command"] == "prompt"
            && value["success"] == false
            && value["error"]
                .as_str()
                .is_some_and(|why| why.starts_with(COMPACTING));
        match self.pi_turn() {
            Some(turn) if busy => {
                turn.pi.waits = true;
                true
            }
            _ => false,
        }
    }

    /// The message Pi can take now that the chat is shorter.
    pub fn pi_prompt_again(&mut self, value: &Value) -> Option<String> {
        if value["type"] != "compaction_end" || self.stopped {
            return None;
        }
        let turn = self.pi_turn()?;
        std::mem::take(&mut turn.pi.waits).then(|| turn.pi.prompt.clone())
    }

    /// Whether Pi makes the chat shorter now, which it can't be told to stop.
    pub fn pi_compacts(&self) -> bool {
        self.turn
            .as_ref()
            .filter(|turn| !turn.terminal_sent)
            .is_some_and(|turn| turn.pi.compacts || turn.pi.waits || turn.pi.compaction.is_some())
    }

    /// How a turn that only makes the chat shorter ended.
    pub(crate) fn pi_compacted(&mut self, value: &Value) -> Option<TerminalOutcome> {
        let stopped = self.stopped;
        let turn = self.pi_turn().filter(|turn| turn.pi.compacts)?;
        Some(if value["success"] == true {
            TerminalOutcome::Completed
        } else if stopped {
            TerminalOutcome::Interrupted
        } else if turn.pi.compact_cancelled {
            TerminalOutcome::Cancelled
        } else {
            let why = some_text(&value["error"])
                .unwrap_or_else(|| "Pi couldn't make the chat shorter.".to_owned());
            TerminalOutcome::Failed {
                failure: Failure::new(FailureClass::ProviderError, &why),
            }
        })
    }

    pub fn pi_context_window(&mut self, window: Option<u64>) {
        self.context_window = window;
    }
}
