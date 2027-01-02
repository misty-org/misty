//! JSONL parsers for local Claude Code (`~/.claude/projects/**/*.jsonl`) and Codex
//! (`~/.codex/sessions/**/*.jsonl`) session logs, plus conversion into Misty `ConversationTurn`
//! JSON documents with secret redaction.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use misty_agents::engine::items::{TodoStatus, TodoStep};
use misty_agents::engine::providers::claude::steps::{changes_steps, whole_list, Steps};
use misty_agents::engine::redact::{clip, redact_secrets};
pub(super) use misty_core::clock::now_ms;
use misty_core::files::fs;
use serde_json::{json, Value};

pub(super) const MAX_SESSION_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_JSONL_LINES: usize = 25_000;
const MAX_TURNS_PER_SESSION: usize = 400;
const MAX_TOOLS_PER_TURN: usize = 200;
const MAX_PROMPT_CHARS: usize = 32_000;
const MAX_REPLY_CHARS: usize = 64_000;
const MAX_REASONING_CHARS: usize = 16_000;
const MAX_TOOL_TEXT_CHARS: usize = 4_000;
pub(super) const MAX_TITLE_CHARS: usize = 120;
const MAX_FIRST_PROMPT_CHARS: usize = 240;

pub use super::transcripts::CliSessionEngine;

#[derive(Clone, Debug)]
pub(super) struct ParsedToolCall {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) arguments: Value,
    pub(super) result: Option<String>,
    pub(super) error: Option<String>,
    pub(super) timestamp_ms: i64,
}

/// What a turn holds, in the order it happened. The numbers are places in the turn's own lists.
#[derive(Clone, Debug)]
pub(super) enum ParsedPart {
    Said(usize),
    Thought(usize),
    Tool(usize),
    /// The person wrote this while the agent worked.
    Told(String),
    Compacted {
        before: Option<u64>,
        after: Option<u64>,
    },
}

#[derive(Clone, Debug, Default)]
pub(super) struct ParsedTurn {
    pub(super) prompt: String,
    pub(super) assistant_parts: Vec<String>,
    pub(super) reasoning_parts: Vec<String>,
    pub(super) tools: Vec<ParsedToolCall>,
    pub(super) order: Vec<ParsedPart>,
    /// The agent's list of steps as this turn left it, when the turn changed it.
    pub(super) steps: Option<(Vec<TodoStep>, Option<String>)>,
    pub(super) model: Option<String>,
    pub(super) started_at_ms: i64,
    pub(super) completed_at_ms: i64,
}

#[derive(Clone, Debug)]
pub(super) struct ParsedSession {
    pub(super) session_id: String,
    pub(super) cwd: Option<String>,
    pub(super) title: String,
    pub(super) first_prompt: String,
    pub(super) model: Option<String>,
    pub(super) created_at_ms: i64,
    pub(super) updated_at_ms: i64,
    pub(super) turns: Vec<ParsedTurn>,
    pub(super) is_subagent: bool,
}

impl ParsedTurn {
    fn new(prompt: String, at_ms: i64) -> Self {
        Self {
            prompt,
            started_at_ms: at_ms,
            completed_at_ms: at_ms,
            ..Self::default()
        }
    }

    fn say(&mut self, text: String) {
        self.order
            .push(ParsedPart::Said(self.assistant_parts.len()));
        self.assistant_parts.push(text);
    }

    fn think(&mut self, text: String) {
        self.order
            .push(ParsedPart::Thought(self.reasoning_parts.len()));
        self.reasoning_parts.push(text);
    }

    fn call(&mut self, tool: ParsedToolCall) {
        if self.tools.len() < MAX_TOOLS_PER_TURN {
            self.order.push(ParsedPart::Tool(self.tools.len()));
            self.tools.push(tool);
        }
    }

    fn list(&mut self, steps: Vec<TodoStep>, head: Option<&str>) {
        let steps = steps
            .into_iter()
            .map(|step| TodoStep {
                id: sanitize_text(&step.id, 128),
                text: sanitize_text(&step.text, MAX_TITLE_CHARS * 4),
                ..step
            })
            .collect();
        let head = head.map(|head| sanitize_text(head, MAX_TITLE_CHARS * 4));
        self.steps = Some((steps, head));
    }

    fn compacted(&mut self, before: Option<u64>, after: Option<u64>) {
        self.order.push(ParsedPart::Compacted { before, after });
    }

    fn parts(&self) -> Vec<ParsedPart> {
        if !self.order.is_empty() {
            return self.order.clone();
        }
        let tools = (0..self.tools.len()).map(ParsedPart::Tool);
        let thoughts = (0..self.reasoning_parts.len()).map(ParsedPart::Thought);
        let said = (0..self.assistant_parts.len()).map(ParsedPart::Said);
        tools.chain(thoughts).chain(said).collect()
    }
}

fn system_time_ms(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn parse_timestamp_ms(value: Option<&Value>) -> Option<i64> {
    let val = value?;
    if let Some(text) = val.as_str() {
        if let Ok(parsed) = DateTime::parse_from_rfc3339(text.trim()) {
            return Some(parsed.timestamp_millis());
        }
    }
    if let Some(num) = val.as_i64() {
        return Some(if num > 0 && num < 10_000_000_000 {
            num * 1000
        } else {
            num
        });
    }
    if let Some(num) = val.as_f64() {
        if num.is_finite() && num > 0.0 {
            let ms = if num < 10_000_000_000.0 {
                (num * 1000.0) as i64
            } else {
                num as i64
            };
            return Some(ms);
        }
    }
    None
}

fn iso_from_ms(ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms.max(0))
        .unwrap_or_else(Utc::now)
        .to_rfc3339()
}

pub(super) fn valid_session_id(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= 128
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

pub(super) fn normalize_inline(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn sanitize_text(raw: &str, max_chars: usize) -> String {
    let no_nul = raw.replace('\0', "");
    clip(&redact_secrets(&no_nul), max_chars)
}

fn sanitize_json_value(value: Value, depth: usize) -> Value {
    if depth >= 6 {
        return Value::Null;
    }
    match value {
        Value::String(text) => Value::String(sanitize_text(&text, MAX_TOOL_TEXT_CHARS)),
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .take(32)
                .map(|item| sanitize_json_value(item, depth + 1))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .take(32)
                .map(|(k, v)| (sanitize_text(&k, 128), sanitize_json_value(v, depth + 1)))
                .collect(),
        ),
        other => other,
    }
}

fn extract_text_from_content(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.trim().to_owned();
    }
    let Some(items) = content.as_array() else {
        return String::new();
    };
    let mut parts = Vec::new();
    for item in items {
        let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
        if matches!(kind, "text" | "input_text" | "output_text") {
            if let Some(text) = item.get("text").and_then(Value::as_str) {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    parts.push(trimmed.to_owned());
                }
            }
        }
    }
    parts.join("\n\n")
}

fn is_internal_wrapper_prompt(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return true;
    }
    const PREFIXES: [&str; 13] = [
        "<task-notification>",
        "<agent-message ",
        "<local-command-caveat>",
        "<local-command-stdout>",
        "<local-command-stderr>",
        "<command-name>",
        "<environment_context>",
        "<INSTRUCTIONS>",
        "<permissions instructions>",
        "<collaboration_mode>",
        "# AGENTS.md instructions for ",
        "[Request interrupted by user",
        "Caveat: The messages below were generated by the user while running local commands",
    ];
    PREFIXES.iter().any(|prefix| trimmed.starts_with(prefix))
}

fn strip_codex_prompt_boilerplate(raw: &str) -> String {
    let mut text = raw.trim().to_owned();
    for (open, close) in [
        ("<environment_context>", "</environment_context>"),
        ("<INSTRUCTIONS>", "</INSTRUCTIONS>"),
        ("<permissions instructions>", "</permissions instructions>"),
        ("<collaboration_mode>", "</collaboration_mode>"),
        ("<user_instructions>", "</user_instructions>"),
    ] {
        while let Some(start) = text.find(open) {
            if let Some(end_rel) = text[start..].find(close) {
                let end = start + end_rel + close.len();
                text.replace_range(start..end, "");
                text = text.trim().to_owned();
            } else {
                break;
            }
        }
    }
    if text.starts_with("# AGENTS.md instructions for ") {
        if let Some(end) = text.find("</INSTRUCTIONS>") {
            text = text[end + "</INSTRUCTIONS>".len()..].trim().to_owned();
        } else {
            return String::new();
        }
    }
    text
}

fn fallback_session_id_from_path(engine: CliSessionEngine, path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    match engine {
        CliSessionEngine::Claude => valid_session_id(stem).then(|| stem.to_owned()),
        CliSessionEngine::Gemini
        | CliSessionEngine::OpenCode
        | CliSessionEngine::Cursor
        | CliSessionEngine::Cline => (!stem.is_empty()).then(|| stem.to_owned()),
        CliSessionEngine::Codex => {
            if let Some(rest) = stem.strip_prefix("rollout-") {
                if rest.len() > 36 {
                    let candidate = &rest[rest.len() - 36..];
                    if valid_session_id(candidate) && candidate.matches('-').count() == 4 {
                        return Some(candidate.to_owned());
                    }
                }
            }
            valid_session_id(stem).then(|| stem.to_owned())
        }
    }
}

fn read_jsonl_values(path: &Path) -> Result<(Vec<Value>, i64, i64), String> {
    let meta =
        fs::metadata(path).map_err(|_| "Could not read session file metadata.".to_owned())?;
    if !meta.is_file() {
        return Err("Session path is not a regular file.".into());
    }
    if meta.len() > MAX_SESSION_FILE_BYTES {
        return Err("Session file is too large to import (limit 32 MiB).".into());
    }
    let mtime = meta
        .modified()
        .map(system_time_ms)
        .unwrap_or_else(|_| now_ms());
    let ctime = meta.created().map(system_time_ms).unwrap_or(mtime);

    let file = fs::File::open(path).map_err(|_| "Could not open session file.".to_owned())?;
    let reader = BufReader::new(file);
    let mut records = Vec::new();
    for line_res in reader.lines().take(MAX_JSONL_LINES) {
        let Ok(line) = line_res else {
            continue;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            records.push(val);
        }
    }
    Ok((records, ctime, mtime))
}

pub(super) fn parse_claude_records(
    records: &[Value],
    fallback_id: Option<String>,
    ctime_ms: i64,
    mtime_ms: i64,
) -> Option<ParsedSession> {
    let mut session_id = fallback_id;
    let mut cwd: Option<String> = None;
    let mut custom_title: Option<String> = None;
    let mut summary_title: Option<String> = None;
    let mut last_model: Option<String> = None;
    let mut earliest_ms: Option<i64> = None;
    let mut latest_ms: Option<i64> = None;
    let mut turns: Vec<ParsedTurn> = Vec::new();
    let mut seen_tool_ids: HashSet<String> = HashSet::new();
    let mut seen_assistant_chunks: HashSet<(String, String)> = HashSet::new();
    let mut steps = Steps::default();
    let mut step_calls: HashMap<String, (String, Value)> = HashMap::new();

    for record in records {
        if record.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(ts) = parse_timestamp_ms(record.get("timestamp")) {
            earliest_ms = Some(earliest_ms.map_or(ts, |prev| prev.min(ts)));
            latest_ms = Some(latest_ms.map_or(ts, |prev| prev.max(ts)));
        }
        if session_id.is_none() {
            session_id = record
                .get("sessionId")
                .or_else(|| record.get("session_id"))
                .and_then(Value::as_str)
                .filter(|s| valid_session_id(s))
                .map(str::to_owned);
        }
        if cwd.is_none() {
            cwd = record
                .get("cwd")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
        }

        match record.get("type").and_then(Value::as_str).unwrap_or("") {
            "custom-title" => {
                if let Some(title) = record
                    .get("customTitle")
                    .or_else(|| record.get("title"))
                    .and_then(Value::as_str)
                    .map(normalize_inline)
                    .filter(|s| !s.is_empty())
                {
                    custom_title = Some(title);
                }
            }
            "summary" => {
                if let Some(summary) = record
                    .get("summary")
                    .and_then(Value::as_str)
                    .map(normalize_inline)
                    .filter(|s| !s.is_empty())
                {
                    summary_title = Some(summary);
                }
            }
            "system" => {
                if record["subtype"] == "compact_boundary" {
                    let told = &record["compactMetadata"];
                    if let Some(current) = turns.last_mut() {
                        current.compacted(told["preTokens"].as_u64(), told["postTokens"].as_u64());
                    }
                }
            }
            "attachment" => {
                let told = &record["attachment"];
                let by_person = told["commandMode"]
                    .as_str()
                    .is_none_or(|mode| mode == "prompt")
                    && told["origin"]["kind"]
                        .as_str()
                        .is_none_or(|kind| kind == "human");
                if told["type"] != "queued_command" || told["isMeta"] == true || !by_person {
                    continue;
                }
                let text = extract_text_from_content(&told["prompt"]);
                if is_internal_wrapper_prompt(&text) {
                    continue;
                }
                if let Some(current) = turns.last_mut() {
                    current
                        .order
                        .push(ParsedPart::Told(sanitize_text(&text, MAX_PROMPT_CHARS)));
                }
            }
            "user" => {
                let kind = record["origin"]["kind"].as_str();
                // Claude Code writes these itself. The turn before them goes on.
                if record.get("isMeta").and_then(Value::as_bool) == Some(true)
                    || record["isCompactSummary"] == true
                    || kind.is_some_and(|kind| kind != "human")
                {
                    continue;
                }
                let ts = parse_timestamp_ms(record.get("timestamp")).unwrap_or(mtime_ms);
                let Some(content) = record.get("message").and_then(|m| m.get("content")) else {
                    continue;
                };
                let mut had_tool_results = false;
                if let Some(blocks) = content.as_array() {
                    for block in blocks {
                        if block.get("type").and_then(Value::as_str) != Some("tool_result") {
                            continue;
                        }
                        had_tool_results = true;
                        let tool_use_id = block
                            .get("tool_use_id")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let is_error = block.get("is_error").and_then(Value::as_bool) == Some(true);
                        let raw_result = block
                            .get("content")
                            .map(|c| {
                                c.as_str()
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| extract_text_from_content(c))
                            })
                            .unwrap_or_default();
                        let cleaned = sanitize_text(&raw_result, MAX_TOOL_TEXT_CHARS);
                        if let Some(current) = turns.last_mut() {
                            if let Some((name, input)) = step_calls.remove(tool_use_id) {
                                current.completed_at_ms = current.completed_at_ms.max(ts);
                                if is_error {
                                    current.call(ParsedToolCall {
                                        id: tool_use_id.to_owned(),
                                        name,
                                        arguments: sanitize_json_value(input, 0),
                                        result: None,
                                        error: Some(cleaned),
                                        timestamp_ms: ts,
                                    });
                                    continue;
                                }
                                // Claude Code's note about the result belongs to the only one in a record.
                                let words = Value::from(raw_result);
                                let noted = record
                                    .get("toolUseResult")
                                    .filter(|note| note.is_object() && blocks.len() == 1)
                                    .unwrap_or(&words);
                                if steps.apply(&name, &input, noted) {
                                    current.list(steps.list().to_vec(), steps.head());
                                }
                                continue;
                            }
                            if let Some(tool) =
                                current.tools.iter_mut().find(|t| t.id == tool_use_id)
                            {
                                if is_error {
                                    tool.error = Some(if cleaned.is_empty() {
                                        "Tool failed".into()
                                    } else {
                                        cleaned
                                    });
                                } else if !cleaned.is_empty() {
                                    tool.result = Some(cleaned);
                                }
                                current.completed_at_ms = current.completed_at_ms.max(ts);
                            }
                        }
                    }
                }
                let text = extract_text_from_content(content);
                if text.is_empty()
                    || is_internal_wrapper_prompt(&text)
                    || (had_tool_results && text.len() < 4)
                {
                    continue;
                }
                if turns.len() < MAX_TURNS_PER_SESSION {
                    turns.push(ParsedTurn::new(sanitize_text(&text, MAX_PROMPT_CHARS), ts));
                }
            }
            "assistant" => {
                let ts = parse_timestamp_ms(record.get("timestamp")).unwrap_or(mtime_ms);
                let Some(message) = record.get("message") else {
                    continue;
                };
                if let Some(model) = message
                    .get("model")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.starts_with('<'))
                {
                    last_model = Some(model.to_owned());
                }
                let msg_id = message
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let turn_idx = turns.len();
                let Some(current) = turns.last_mut() else {
                    continue;
                };
                current.completed_at_ms = current.completed_at_ms.max(ts);
                if let Some(model) = &last_model {
                    current.model = Some(model.clone());
                }
                if let Some(text) = message.get("content").and_then(Value::as_str) {
                    let trimmed = text.trim();
                    if !trimmed.is_empty()
                        && seen_assistant_chunks.insert((msg_id.clone(), trimmed.to_owned()))
                    {
                        current.say(sanitize_text(trimmed, MAX_REPLY_CHARS));
                    }
                } else if let Some(blocks) = message.get("content").and_then(Value::as_array) {
                    for block in blocks {
                        match block.get("type").and_then(Value::as_str).unwrap_or("") {
                            "text" => {
                                if let Some(text) = block.get("text").and_then(Value::as_str) {
                                    let trimmed = text.trim();
                                    if !trimmed.is_empty()
                                        && seen_assistant_chunks
                                            .insert((msg_id.clone(), trimmed.to_owned()))
                                    {
                                        current.say(sanitize_text(trimmed, MAX_REPLY_CHARS));
                                    }
                                }
                            }
                            "thinking" => {
                                if let Some(thinking) =
                                    block.get("thinking").and_then(Value::as_str)
                                {
                                    let trimmed = thinking.trim();
                                    if !trimmed.is_empty() {
                                        current.think(sanitize_text(trimmed, MAX_REASONING_CHARS));
                                    }
                                }
                            }
                            "tool_use" => {
                                let tool_id = block
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| {
                                        format!("tool_{}_{}", turn_idx, current.tools.len())
                                    });
                                if !seen_tool_ids.insert(tool_id.clone()) {
                                    continue;
                                }
                                let name =
                                    block.get("name").and_then(Value::as_str).unwrap_or("tool");
                                let input = block.get("input").cloned().unwrap_or(Value::Null);
                                if name == "TodoWrite" {
                                    current.list(whole_list(&input), None);
                                    continue;
                                }
                                if changes_steps(name) {
                                    step_calls.insert(tool_id, (name.to_owned(), input));
                                    continue;
                                }
                                let arguments = sanitize_json_value(input, 0);
                                current.call(ParsedToolCall {
                                    id: tool_id,
                                    name: sanitize_text(name, 128),
                                    arguments,
                                    result: None,
                                    error: None,
                                    timestamp_ms: ts,
                                });
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let session_id = session_id?;
    let first_prompt_raw = turns.first().map(|t| t.prompt.as_str()).unwrap_or("");
    let first_prompt = clip(&normalize_inline(first_prompt_raw), MAX_FIRST_PROMPT_CHARS);
    let raw_title = custom_title
        .or(summary_title)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if first_prompt.is_empty() {
                "Claude Code session".into()
            } else {
                first_prompt.clone()
            }
        });

    Some(ParsedSession {
        session_id,
        cwd,
        title: sanitize_text(&raw_title, MAX_TITLE_CHARS),
        first_prompt,
        model: last_model,
        created_at_ms: earliest_ms.unwrap_or(ctime_ms),
        updated_at_ms: latest_ms.unwrap_or(mtime_ms),
        turns,
        is_subagent: false,
    })
}

/// Codex writes each thought down twice, once as it was told and once with the model's answer.
fn codex_thought(turn: &mut ParsedTurn, raw: &str) {
    let text = sanitize_text(raw.trim(), MAX_REASONING_CHARS);
    if !text.is_empty() && !turn.reasoning_parts.contains(&text) {
        turn.think(text);
    }
}

fn codex_plan(args: &Value) -> Vec<TodoStep> {
    args["plan"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(at, step)| {
            Some(TodoStep {
                id: format!("plan-{at}"),
                text: step["step"].as_str()?.trim().to_owned(),
                status: match step["status"].as_str() {
                    Some("completed") => TodoStatus::Completed,
                    Some("in_progress") => TodoStatus::Running,
                    _ => TodoStatus::Pending,
                },
                note: None,
                depth: 0,
            })
        })
        .collect()
}

/// What a Codex call answered, as words, and whether it failed. Older versions wrap a command's output in JSON.
fn codex_output(output: &Value) -> (String, bool) {
    let wrapped = output
        .as_str()
        .filter(|text| text.starts_with('{'))
        .and_then(|text| serde_json::from_str::<Value>(text).ok());
    if let Some(wrapped) = wrapped.as_ref().filter(|told| told["output"].is_string()) {
        let failed = wrapped["metadata"]["exit_code"]
            .as_i64()
            .is_some_and(|code| code != 0);
        return (
            wrapped["output"].as_str().unwrap_or_default().to_owned(),
            failed,
        );
    }
    if let Some(text) = output.as_str() {
        return (text.to_owned(), false);
    }
    let words = extract_text_from_content(output);
    let text = match words.is_empty() && !output.is_null() && !output.is_array() {
        true => output["content"]
            .as_str()
            .map_or_else(|| output.to_string(), str::to_owned),
        false => words,
    };
    (text, output["success"] == false)
}

pub(super) fn parse_codex_records(
    records: &[Value],
    fallback_id: Option<String>,
    ctime_ms: i64,
    mtime_ms: i64,
) -> Option<ParsedSession> {
    let mut session_id = fallback_id;
    let mut cwd: Option<String> = None;
    let mut last_model: Option<String> = None;
    let mut earliest_ms: Option<i64> = None;
    let mut latest_ms: Option<i64> = None;
    let mut turns: Vec<ParsedTurn> = Vec::new();
    let mut is_subagent = false;

    let push_user_turn = |turns: &mut Vec<ParsedTurn>, raw_text: &str, ts: i64| {
        let stripped = strip_codex_prompt_boilerplate(raw_text);
        if stripped.is_empty() || is_internal_wrapper_prompt(&stripped) {
            return;
        }
        let clean = sanitize_text(&stripped, MAX_PROMPT_CHARS);
        if let Some(last) = turns.last() {
            if last.assistant_parts.is_empty()
                && last.tools.is_empty()
                && normalize_inline(&last.prompt) == normalize_inline(&clean)
            {
                return;
            }
        }
        if turns.len() < MAX_TURNS_PER_SESSION {
            turns.push(ParsedTurn::new(clean, ts));
        }
    };

    let push_assistant_text =
        |turns: &mut Vec<ParsedTurn>, raw_text: &str, ts: i64, model: &Option<String>| {
            let trimmed = raw_text.trim();
            if trimmed.is_empty() {
                return;
            }
            let Some(current) = turns.last_mut() else {
                return;
            };
            let clean = sanitize_text(trimmed, MAX_REPLY_CHARS);
            if current
                .assistant_parts
                .last()
                .is_some_and(|prev| normalize_inline(prev) == normalize_inline(&clean))
            {
                return;
            }
            current.say(clean);
            current.completed_at_ms = current.completed_at_ms.max(ts);
            if let Some(m) = model {
                current.model = Some(m.clone());
            }
        };

    for record in records {
        let ts = parse_timestamp_ms(record.get("timestamp"))
            .or_else(|| {
                record
                    .get("payload")
                    .and_then(|p| parse_timestamp_ms(p.get("timestamp")))
            })
            .unwrap_or(mtime_ms);
        if parse_timestamp_ms(record.get("timestamp")).is_some() {
            earliest_ms = Some(earliest_ms.map_or(ts, |prev| prev.min(ts)));
            latest_ms = Some(latest_ms.map_or(ts, |prev| prev.max(ts)));
        }

        match record.get("type").and_then(Value::as_str).unwrap_or("") {
            "session_meta" => {
                if let Some(payload) = record.get("payload") {
                    if let Some(id) = payload
                        .get("id")
                        .and_then(Value::as_str)
                        .filter(|s| valid_session_id(s))
                    {
                        session_id = Some(id.to_owned());
                    }
                    if cwd.is_none() {
                        cwd = payload
                            .get("cwd")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned);
                    }
                    if let Some(source) = payload.get("source") {
                        if source.as_str() == Some("subagent")
                            || source
                                .as_object()
                                .is_some_and(|obj| obj.contains_key("subagent"))
                        {
                            is_subagent = true;
                        }
                    }
                }
            }
            "turn_context" => {
                if let Some(payload) = record.get("payload") {
                    if cwd.is_none() {
                        cwd = payload
                            .get("cwd")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned);
                    }
                    if let Some(model) = payload
                        .get("model")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        last_model = Some(model.to_owned());
                    }
                }
            }
            "event_msg" => {
                let Some(payload) = record.get("payload") else {
                    continue;
                };
                match payload.get("type").and_then(Value::as_str).unwrap_or("") {
                    "user_message" => {
                        if let Some(msg) = payload.get("message").and_then(Value::as_str) {
                            push_user_turn(&mut turns, msg, ts);
                        }
                    }
                    "agent_message" => {
                        if let Some(msg) = payload.get("message").and_then(Value::as_str) {
                            push_assistant_text(&mut turns, msg, ts, &last_model);
                        }
                    }
                    "agent_reasoning" => {
                        if let Some(text) = payload.get("text").and_then(Value::as_str) {
                            if let Some(current) = turns.last_mut() {
                                codex_thought(current, text);
                            }
                        }
                    }
                    _ => {}
                }
            }
            "response_item" => {
                let Some(payload) = record.get("payload") else {
                    continue;
                };
                match payload.get("type").and_then(Value::as_str).unwrap_or("") {
                    "message" => {
                        let role = payload.get("role").and_then(Value::as_str).unwrap_or("");
                        let text = payload
                            .get("content")
                            .map(extract_text_from_content)
                            .unwrap_or_default();
                        match role {
                            "user" => push_user_turn(&mut turns, &text, ts),
                            "assistant" => push_assistant_text(&mut turns, &text, ts, &last_model),
                            _ => {}
                        }
                    }
                    "reasoning" => {
                        if let Some(summary) = payload.get("summary").and_then(Value::as_array) {
                            if let Some(current) = turns.last_mut() {
                                for text in summary
                                    .iter()
                                    .filter_map(|item| item.get("text").and_then(Value::as_str))
                                {
                                    codex_thought(current, text);
                                }
                            }
                        }
                    }
                    "web_search_call" => {
                        let action = &payload["action"];
                        let id = payload["id"].as_str().map(str::to_owned);
                        if let (Some(current), true) = (turns.last_mut(), action.is_object()) {
                            let id =
                                id.unwrap_or_else(|| format!("search_{}", current.tools.len()));
                            current.call(ParsedToolCall {
                                id,
                                name: "web_search".into(),
                                arguments: sanitize_json_value(action.clone(), 0),
                                result: None,
                                error: None,
                                timestamp_ms: ts,
                            });
                            current.completed_at_ms = current.completed_at_ms.max(ts);
                        }
                    }
                    "function_call" | "custom_tool_call" | "local_shell_call" => {
                        let turn_idx = turns.len();
                        let Some(current) = turns.last_mut() else {
                            continue;
                        };
                        let call_id = payload
                            .get("call_id")
                            .or_else(|| payload.get("id"))
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                            .unwrap_or_else(|| {
                                format!("call_{}_{}", turn_idx, current.tools.len())
                            });
                        if current.tools.iter().any(|t| t.id == call_id) {
                            continue;
                        }
                        let name = payload.get("name").and_then(Value::as_str).unwrap_or(
                            if payload.get("type").and_then(Value::as_str)
                                == Some("local_shell_call")
                            {
                                "shell"
                            } else {
                                "tool"
                            },
                        );
                        let raw_args = payload
                            .get("arguments")
                            .or_else(|| payload.get("input"))
                            .or_else(|| payload.get("action"))
                            .cloned()
                            .unwrap_or(Value::Null);
                        let parsed_args = match raw_args {
                            Value::String(ref s) => serde_json::from_str::<Value>(s)
                                .unwrap_or_else(|_| Value::String(s.clone())),
                            other => other,
                        };
                        if name == "update_plan" {
                            let head = parsed_args["explanation"].as_str().map(str::to_owned);
                            current.list(codex_plan(&parsed_args), head.as_deref());
                            continue;
                        }
                        // Codex keeps the server a tool belongs to beside its name.
                        let name = match payload["namespace"].as_str() {
                            Some(of) if of.starts_with("mcp__") && !name.starts_with("mcp__") => {
                                format!("{}__{name}", of.trim_end_matches('_'))
                            }
                            _ => name.to_owned(),
                        };
                        current.call(ParsedToolCall {
                            id: call_id,
                            name: sanitize_text(&name, 128),
                            arguments: sanitize_json_value(parsed_args, 0),
                            result: None,
                            error: None,
                            timestamp_ms: ts,
                        });
                        current.completed_at_ms = current.completed_at_ms.max(ts);
                    }
                    "function_call_output" | "custom_tool_call_output" => {
                        let call_id = payload.get("call_id").and_then(Value::as_str).unwrap_or("");
                        let (raw_out, failed) = codex_output(&payload["output"]);
                        let cleaned = sanitize_text(&raw_out, MAX_TOOL_TEXT_CHARS);
                        if let Some(current) = turns.last_mut() {
                            if let Some(tool) = current.tools.iter_mut().find(|t| t.id == call_id) {
                                if failed {
                                    tool.error = Some(if cleaned.is_empty() {
                                        "Tool failed".into()
                                    } else {
                                        cleaned
                                    });
                                } else if !cleaned.is_empty() {
                                    tool.result = Some(cleaned);
                                }
                                current.completed_at_ms = current.completed_at_ms.max(ts);
                            }
                        }
                    }
                    _ => {}
                }
            }
            "compacted" => {
                if let Some(current) = turns.last_mut() {
                    current.compacted(None, None);
                }
            }
            "message" => {
                let role = record.get("role").and_then(Value::as_str).unwrap_or("");
                let text = record
                    .get("content")
                    .map(extract_text_from_content)
                    .unwrap_or_default();
                match role {
                    "user" => push_user_turn(&mut turns, &text, ts),
                    "assistant" => push_assistant_text(&mut turns, &text, ts, &last_model),
                    _ => {}
                }
            }
            "" => {
                if session_id.is_none() {
                    session_id = record
                        .get("id")
                        .and_then(Value::as_str)
                        .filter(|s| valid_session_id(s))
                        .map(str::to_owned);
                }
                if cwd.is_none() {
                    cwd = record
                        .get("cwd")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                }
            }
            _ => {}
        }
    }

    let session_id = session_id?;
    let first_prompt_raw = turns.first().map(|t| t.prompt.as_str()).unwrap_or("");
    let first_prompt = clip(&normalize_inline(first_prompt_raw), MAX_FIRST_PROMPT_CHARS);
    let raw_title = if first_prompt.is_empty() {
        "Codex session".to_owned()
    } else {
        first_prompt.clone()
    };

    Some(ParsedSession {
        session_id,
        cwd,
        title: sanitize_text(&raw_title, MAX_TITLE_CHARS),
        first_prompt,
        model: last_model,
        created_at_ms: earliest_ms.unwrap_or(ctime_ms),
        updated_at_ms: latest_ms.unwrap_or(mtime_ms),
        turns,
        is_subagent,
    })
}

pub(super) fn parse_session_file(
    engine: CliSessionEngine,
    path: &Path,
) -> Result<ParsedSession, String> {
    let (records, ctime_ms, mtime_ms) = read_jsonl_values(path)?;
    let fallback_id = fallback_session_id_from_path(engine, path);
    let parsed = match engine {
        CliSessionEngine::Claude => parse_claude_records(&records, fallback_id, ctime_ms, mtime_ms),
        CliSessionEngine::Codex => parse_codex_records(&records, fallback_id, ctime_ms, mtime_ms),
        CliSessionEngine::Gemini
        | CliSessionEngine::OpenCode
        | CliSessionEngine::Cursor
        | CliSessionEngine::Cline => None,
    };
    parsed.ok_or_else(|| "Could not parse session metadata.".to_owned())
}

pub(super) fn build_conversation_turn_json(
    account: &str,
    conversation_id: &str,
    workspace_id: &str,
    engine: CliSessionEngine,
    turn_index: usize,
    turn: &ParsedTurn,
) -> (String, i64, String) {
    let short_conv: String = conversation_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(12)
        .collect();
    let run_id = format!("imp_{short_conv}_{:04}", turn_index + 1);
    let started_iso = iso_from_ms(turn.started_at_ms);
    let completed_iso = iso_from_ms(turn.completed_at_ms.max(turn.started_at_ms));

    let mut events: Vec<Value> = Vec::new();
    let mut seq: i64 = 1;
    events.push(json!({
        "run_id": run_id,
        "seq": seq,
        "kind": "accepted",
        "timestamp": started_iso,
        "payload": {},
    }));
    seq += 1;

    let mut running_payload = json!({ "provider": engine.as_str() });
    if let Some(model) = &turn.model {
        running_payload["model"] = json!(model);
    }
    events.push(json!({
        "run_id": run_id,
        "seq": seq,
        "kind": "running",
        "timestamp": started_iso,
        "payload": running_payload,
    }));
    seq += 1;

    let mut tell = |kind: &str, at: &str, payload: Value| {
        events.push(json!({
            "run_id": run_id,
            "seq": seq,
            "kind": kind,
            "timestamp": at,
            "payload": payload,
        }));
        seq += 1;
    };
    let mut at = started_iso.clone();
    let mut said: Vec<String> = Vec::new();
    let mut words_left = MAX_REPLY_CHARS;
    let mut thoughts_left = MAX_REASONING_CHARS;
    for (place, part) in turn.parts().into_iter().enumerate() {
        match part {
            ParsedPart::Tool(which) => {
                let Some(tool) = turn.tools.get(which) else {
                    continue;
                };
                at = iso_from_ms(tool.timestamp_ms);
                let mut payload = json!({
                    "item_id": tool.id,
                    "tool": tool.name,
                    "arguments": tool.arguments,
                });
                if let Some(result) = &tool.result {
                    payload["result"] = json!(result);
                }
                if let Some(error) = &tool.error {
                    payload["error"] = json!(error);
                }
                tell("tool_call", &at, payload);
            }
            ParsedPart::Thought(which) => {
                let text = turn.reasoning_parts.get(which).map(String::as_str);
                let text = clip(text.unwrap_or_default(), thoughts_left);
                if text.trim().is_empty() {
                    continue;
                }
                thoughts_left -= text.chars().count();
                tell(
                    "reasoning_delta",
                    &at,
                    json!({ "item_id": format!("thought-{place}"), "delta": text }),
                );
            }
            ParsedPart::Said(which) => {
                let text = turn.assistant_parts.get(which).map(String::as_str);
                let text = clip(text.unwrap_or_default(), words_left);
                if text.trim().is_empty() {
                    continue;
                }
                words_left -= text.chars().count();
                tell(
                    "message",
                    &at,
                    json!({ "item_id": format!("answer-{place}"), "text": text }),
                );
                said.push(text);
            }
            ParsedPart::Told(text) => tell(
                "item",
                &at,
                json!({ "item": {
                    "id": format!("{run_id}-told-{place}"),
                    "type": "user_message",
                    "status": "completed",
                    "text": text,
                    "attachments": [],
                    "intent": "steer",
                } }),
            ),
            ParsedPart::Compacted { before, after } => tell(
                "item",
                &at,
                json!({ "item": {
                    "id": format!("{run_id}-compacted-{place}"),
                    "type": "compaction",
                    "status": "completed",
                    "beforeTokens": before,
                    "afterTokens": after,
                } }),
            ),
        }
    }
    if let Some((steps, head)) = turn.steps.as_ref().filter(|(steps, _)| !steps.is_empty()) {
        tell(
            "item",
            &completed_iso,
            json!({ "item": {
                "id": format!("{run_id}-steps"),
                "type": "todo_list",
                "status": "completed",
                "steps": steps,
                "explanation": head,
            } }),
        );
    }

    // The window keeps the parts in place only while the whole answer is exactly what they hold.
    let reply_text = said.join("\n\n");
    let mut completed_payload = json!({ "text": reply_text });
    if let Some(model) = &turn.model {
        completed_payload["model"] = json!(model);
    }
    events.push(json!({
        "run_id": run_id,
        "seq": seq,
        "kind": "completed",
        "timestamp": completed_iso,
        "payload": completed_payload,
    }));
    seq += 1;

    let doc = json!({
        "run": {
            "id": run_id,
            "owner_user_id": account,
            "actor_kind": "human",
            "session_id": conversation_id,
            "workspace_id": workspace_id,
            "device_id": "local",
            "prompt": turn.prompt,
            "created_at": started_iso,
            "engine": engine.as_str(),
            "started_by": "person",
            "written_by": { "human": account },
        },
        "events": events,
        "nextSeq": seq,
        "status": "completed",
    });

    (run_id, turn.started_at_ms, doc.to_string())
}
