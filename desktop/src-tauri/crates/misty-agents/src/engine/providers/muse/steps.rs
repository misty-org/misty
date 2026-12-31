//! Muse's steps as Misty's: commands, file changes, searches, tools, helpers and workflows.

use serde_json::Value;

use crate::engine::items::{
    FileChangeDetail, FileChangeKind, Item, ItemBody, ItemStatus, SearchKind, SearchResult,
    TodoStatus, TodoStep, COMMAND_OUTPUT_CAP,
};
use crate::engine::redact::keep_tail;

use super::wire;

const MOST_RESULTS: usize = 50;
/// The three lines around a change that a diff shows.
const AROUND: usize = 3;

/// These have a row of their own: a checklist, a question, a helper and a workflow.
const HAS_ITS_OWN_ROW: [&str; 4] = [
    "write_todos",
    "request_user_input",
    "subagent_spawn",
    "workflow",
];

pub struct Shown {
    pub body: ItemBody,
    pub status: ItemStatus,
    pub title: Option<String>,
}

/// Whether Muse keeps this one to itself. A tool that failed is always shown.
pub fn is_hidden(item: &wire::Item) -> bool {
    match item.kind.as_str() {
        "userMessage" | "reminderChild" => true,
        "toolCall" => {
            status_of(item) != ItemStatus::Failed
                && item
                    .tool
                    .as_deref()
                    .is_some_and(|tool| HAS_ITS_OWN_ROW.contains(&tool))
        }
        _ => false,
    }
}

pub fn status_of(item: &wire::Item) -> ItemStatus {
    match item.status.as_str() {
        "inProgress" if item.kind == "subagent" => match item.control_status.as_deref() {
            Some("resultReady") => ItemStatus::Completed,
            _ => ItemStatus::Running,
        },
        "inProgress" | "pending" | "scheduled" => ItemStatus::Running,
        "completed" => ItemStatus::Completed,
        "cancelled" | "canceled" => ItemStatus::Cancelled,
        "interrupted" => ItemStatus::Interrupted,
        _ => ItemStatus::Failed,
    }
}

fn some(text: Option<&str>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

fn first(args: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| some(args[*key].as_str()))
}

/// What a tool was called with. Muse sends it as JSON in a text.
pub fn args_of(raw: &Value) -> Value {
    match raw {
        Value::String(text) => serde_json::from_str(text).unwrap_or_else(|_| raw.clone()),
        other => other.clone(),
    }
}

/// An MCP tool can be called anything, so its name says nothing about what it does.
fn server_and_tool(name: &str) -> Option<(String, String)> {
    let rest = name.strip_prefix("mcp__")?;
    let (server, tool) = rest.split_once("__")?;
    (!server.is_empty() && !tool.is_empty()).then(|| (server.to_owned(), tool.to_owned()))
}

fn says(name: &str, words: &[&str]) -> bool {
    let name = name.to_ascii_lowercase();
    !name.contains("__") && words.iter().any(|word| name.contains(word))
}

pub fn is_shell(name: &str) -> bool {
    says(name, &["shell", "bash", "exec_command"])
}

pub fn is_edit(name: &str) -> bool {
    says(name, &["write", "edit", "patch"])
}

pub fn command_of(args: &Value) -> Option<String> {
    first(args, &["command", "cmd"])
}

pub fn path_of(args: &Value) -> Option<String> {
    first(args, &["file_path", "path", "filePath"])
}

pub fn before_of(args: &Value) -> Option<&str> {
    ["old_string", "old_str", "oldStr", "oldText"]
        .iter()
        .find_map(|key| args[*key].as_str())
}

pub fn after_of(args: &Value) -> Option<&str> {
    ["new_string", "new_str", "newStr", "newText", "content"]
        .iter()
        .find_map(|key| args[*key].as_str())
}

/// The one stretch that differs between two texts, with a few lines around it.
fn hunk(old: &str, new: &str) -> Option<String> {
    if old == new {
        return None;
    }
    let (before, after): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let shorter = before.len().min(after.len());
    let head = before
        .iter()
        .zip(&after)
        .take_while(|(old, new)| old == new)
        .count();
    let tail = before
        .iter()
        .rev()
        .zip(after.iter().rev())
        .take(shorter - head)
        .take_while(|(old, new)| old == new)
        .count();
    let start = head.saturating_sub(AROUND);
    let more = tail.min(AROUND);
    let (old_end, new_end) = (before.len() - tail, after.len() - tail);
    let span = |end: usize| {
        let count = end + more - start;
        format!("{},{count}", if count == 0 { start } else { start + 1 })
    };
    let mut out = format!("@@ -{} +{} @@", span(old_end), span(new_end));
    for (mark, lines) in [
        (' ', &before[start..head]),
        ('-', &before[head..old_end]),
        ('+', &after[head..new_end]),
        (' ', &before[old_end..old_end + more]),
    ] {
        for line in lines {
            out.push('\n');
            out.push(mark);
            out.push_str(line);
        }
    }
    Some(out)
}

fn whole_patch(path: &str, diff: &str) -> String {
    if !diff.starts_with("@@") {
        return diff.to_owned();
    }
    let name = path.replace('\\', "/");
    let name = name.trim_start_matches('/');
    format!("diff --git a/{name} b/{name}\n--- a/{name}\n+++ b/{name}\n{diff}")
}

fn counts(diff: &str) -> (u32, u32) {
    let lines = |mark: char, header: &str| {
        let count = diff
            .lines()
            .filter(|line| line.starts_with(mark) && !line.starts_with(header))
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    };
    (lines('+', "+++ "), lines('-', "--- "))
}

fn file_change(args: &Value) -> Option<ItemBody> {
    let path = path_of(args)?;
    let given = first(args, &["diff", "patch", "diffStr"]);
    let before = before_of(args);
    // A whole file is written over what was there, which Muse doesn't tell.
    let kind = if given.is_some() || before.is_some() {
        FileChangeKind::Update
    } else {
        FileChangeKind::Unknown
    };
    let diff = given.or_else(|| hunk(before.unwrap_or(""), after_of(args)?));
    let (additions, deletions) = match diff.as_deref().map(counts) {
        Some((added, removed)) => (Some(added), Some(removed)),
        None => (None, None),
    };
    Some(ItemBody::FileChange {
        path: path.clone(),
        additions,
        deletions,
        diff: diff.as_deref().map(|diff| whole_patch(&path, diff)),
        changes: vec![FileChangeDetail {
            path,
            kind,
            move_to: None,
            diff,
        }],
    })
}

fn web_results(output: &str) -> Vec<SearchResult> {
    let told: Value = serde_json::from_str(output).unwrap_or(Value::Null);
    told["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|result| {
            Some(SearchResult {
                title: some(result["title"].as_str()),
                location: some(result["url"].as_str())?,
                snippet: some(result["snippet"].as_str()),
            })
        })
        .take(MOST_RESULTS)
        .collect()
}

fn line_results(output: &str) -> Vec<SearchResult> {
    output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(MOST_RESULTS)
        .map(|line| SearchResult {
            title: None,
            location: line.trim_end().to_owned(),
            snippet: None,
        })
        .collect()
}

/// What a command printed and how it ended. Muse puts both in one JSON text, and other versions print it as it is.
fn command_output(item: &wire::Item) -> (Option<String>, Option<i32>, bool) {
    let cut = item.truncated.unwrap_or(false);
    let Some(raw) = item.visible_output.as_deref() else {
        return (None, item.exit_code, cut);
    };
    match serde_json::from_str::<Value>(raw) {
        Ok(told) if told["output"].is_string() => (
            told["output"].as_str().map(str::to_owned),
            told["exit_code"]
                .as_i64()
                .and_then(|code| i32::try_from(code).ok())
                .or(item.exit_code),
            cut || told["truncated"] == true,
        ),
        _ => (Some(raw.to_owned()), item.exit_code, cut),
    }
}

fn command(item: &wire::Item, args: &Value, status: ItemStatus) -> ItemBody {
    let (output, exit_code, cut) = command_output(item);
    let failed = status == ItemStatus::Failed || exit_code.is_some_and(|code| code != 0);
    let output = output
        .filter(|output| !output.is_empty())
        .or_else(|| failed.then(|| item.why().map(str::to_owned)).flatten());
    let (output, over) = match output.as_deref() {
        Some(output) => {
            let (tail, over) = keep_tail(output, COMMAND_OUTPUT_CAP);
            (Some(tail.to_owned()), over)
        }
        None => (None, false),
    };
    ItemBody::Command {
        command: some(item.command_text.as_deref())
            .or_else(|| command_of(args))
            .or_else(|| some(item.fallback_text.as_deref()))
            .unwrap_or_default(),
        cwd: first(args, &["cwd", "workdir"]),
        output,
        output_truncated: cut || over,
        exit_code,
        failed_output: failed,
    }
}

fn tool(name: &str, item: &wire::Item, args: Value) -> ItemBody {
    let (server, name) = match server_and_tool(name) {
        Some((server, tool)) => (Some(server), tool),
        None => (None, name.to_owned()),
    };
    let output = item
        .visible_output
        .as_deref()
        .filter(|output| !output.is_empty())
        .or_else(|| item.why())
        .map(|output| {
            serde_json::from_str(output).unwrap_or_else(|_| Value::String(output.to_owned()))
        });
    ItemBody::Tool {
        name,
        server,
        input: args,
        output,
        pictures: Vec::new(),
    }
}

fn tool_body(item: &wire::Item, status: ItemStatus) -> ItemBody {
    let args = args_of(&item.args);
    let name = item.tool.as_deref().unwrap_or("tool");
    if item.kind == "userShell" || is_shell(name) {
        return command(item, &args, status);
    }
    // Only a tool keeps the words that say why it failed.
    if status == ItemStatus::Failed {
        return tool(name, item, args);
    }
    if is_edit(name) {
        if let Some(body) = file_change(&args) {
            return body;
        }
    }
    let output = item.visible_output.as_deref().unwrap_or("");
    if says(name, &["web", "browse", "fetch"]) {
        if let Some(query) = first(&args, &["query", "url", "pattern"]) {
            return ItemBody::Search {
                kind: SearchKind::Web,
                queries: vec![query],
                results: web_results(output),
            };
        }
    }
    let files = match name {
        "grep" | "grep_search" | "rg" => Some(SearchKind::Grep),
        "glob" | "glob_search" | "find_files" | "search_files" | "file_search" => {
            Some(SearchKind::Files)
        }
        _ => None,
    };
    if let (Some(kind), Some(query)) = (files, first(&args, &["pattern", "query"])) {
        return ItemBody::Search {
            kind,
            queries: vec![query],
            results: line_results(output),
        };
    }
    if matches!(name, "read" | "read_file" | "view_file") {
        if let Some(path) = path_of(&args) {
            return ItemBody::FileRead { path, range: None };
        }
    }
    tool(name, item, args)
}

fn helper(item: &wire::Item) -> ItemBody {
    ItemBody::Subagent {
        subagent_id: some(item.subagent_id.as_deref()).unwrap_or_else(|| item.item_id.clone()),
        prompt: some(item.objective.as_deref())
            .or_else(|| some(item.fallback_text.as_deref()))
            .unwrap_or_default(),
        progress: None,
        result: item
            .result
            .as_ref()
            .and_then(|result| {
                some(result.text.as_deref()).or_else(|| some(Some(result.summary.as_str())))
            })
            .or_else(|| {
                (status_of(item) == ItemStatus::Failed)
                    .then(|| item.why().map(str::to_owned))
                    .flatten()
            }),
    }
}

pub fn child_status(child: &wire::WorkflowChild) -> ItemStatus {
    if child.failure_kind.is_some() {
        return ItemStatus::Failed;
    }
    match child.terminal.as_deref().unwrap_or(child.status.as_str()) {
        "completed" => ItemStatus::Completed,
        "cancelled" | "canceled" => ItemStatus::Cancelled,
        "failed" | "error" | "timedOut" => ItemStatus::Failed,
        "terminal" => ItemStatus::Completed,
        _ => ItemStatus::Running,
    }
}

pub fn child(child: &wire::WorkflowChild) -> Shown {
    let title = some(child.label.as_deref());
    Shown {
        status: child_status(child),
        body: ItemBody::Subagent {
            subagent_id: child.child_id.clone(),
            prompt: title.clone().unwrap_or_default(),
            progress: None,
            result: some(child.failure_reason.as_deref()),
        },
        title,
    }
}

fn workflow(item: &wire::Item) -> ItemBody {
    let children = item.children.as_deref().unwrap_or_default();
    let done = children
        .iter()
        .filter(|child| child_status(child).is_terminal())
        .count();
    ItemBody::Subagent {
        subagent_id: some(item.workflow_run_id.as_deref()).unwrap_or_else(|| item.item_id.clone()),
        prompt: some(item.fallback_text.as_deref())
            .or_else(|| some(item.entry_id.as_deref()))
            .unwrap_or_default(),
        progress: (!children.is_empty() && item.is_open())
            .then(|| format!("{done} of {} done", children.len())),
        result: some(item.final_summary.as_deref())
            .or_else(|| (!item.is_open()).then(|| item.why().map(str::to_owned))?),
    }
}

/// A step as it stands now. Not for what an agent says or thinks, which is streamed.
pub fn shown(item: &wire::Item) -> Shown {
    let status = status_of(item);
    let (body, title) = match item.kind.as_str() {
        "subagent" => (helper(item), some(item.role.as_deref())),
        "workflow" => (workflow(item), some(item.entry_id.as_deref())),
        "compaction" => (
            ItemBody::Compaction {
                before_tokens: None,
                after_tokens: None,
                summary: some(item.text.as_deref()),
            },
            None,
        ),
        "toolCall" | "userShell" => (tool_body(item, status), None),
        other => (tool(other, item, args_of(&item.args)), None),
    };
    let status = match &body {
        ItemBody::Command {
            exit_code: Some(code),
            ..
        } if *code != 0 && status == ItemStatus::Completed => ItemStatus::Failed,
        _ => status,
    };
    Shown {
        body,
        status,
        title,
    }
}

/// Puts what is known now into a step, and keeps what Muse only said once.
pub fn put(item: &mut Item, shown: Shown, now: i64) {
    let Shown {
        mut body,
        status,
        title,
    } = shown;
    match (&item.body, &mut body) {
        (
            ItemBody::Command {
                output: kept,
                output_truncated: cut,
                ..
            },
            ItemBody::Command {
                output,
                output_truncated,
                ..
            },
        ) if output.is_none() => {
            *output = kept.clone();
            *output_truncated |= cut;
        }
        (ItemBody::Subagent { prompt: kept, .. }, ItemBody::Subagent { prompt, .. })
            if prompt.is_empty() =>
        {
            prompt.clone_from(kept);
        }
        _ => {}
    }
    item.body = body;
    if title.is_some() {
        item.title = title;
    }
    if status.is_terminal() {
        item.finish(status, now);
    } else {
        item.status = status;
        item.completed_at_ms = None;
    }
}

/// The checklist, without empty and cancelled steps.
pub fn todo_steps(params: &Value) -> Vec<TodoStep> {
    params["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|step| {
            let status = match step["status"].as_str()? {
                "completed" => TodoStatus::Completed,
                "inProgress" => TodoStatus::Running,
                "cancelled" | "canceled" => return None,
                _ => TodoStatus::Pending,
            };
            Some((some(step["text"].as_str())?, status))
        })
        .enumerate()
        .map(|(index, (text, status))| TodoStep {
            id: format!("todo-{}", index + 1),
            text,
            status,
            note: None,
            depth: 0,
        })
        .collect()
}
