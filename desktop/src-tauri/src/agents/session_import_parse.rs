//! JSONL parsers for local Claude Code (`~/.claude/projects/**/*.jsonl`) and Codex
//! (`~/.codex/sessions/**/*.jsonl`) session logs, plus conversion into Misty `ConversationTurn`
//! JSON documents with secret redaction.

use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use misty_agents::engine::redact::{clip, redact_secrets};
pub(super) use misty_core::clock::now_ms;
use misty_core::files::fs;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub(super) const MAX_SESSION_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_JSONL_LINES: usize = 25_000;
const MAX_TURNS_PER_SESSION: usize = 400;
const MAX_TOOLS_PER_TURN: usize = 80;
const MAX_PROMPT_CHARS: usize = 32_000;
const MAX_REPLY_CHARS: usize = 64_000;
const MAX_REASONING_CHARS: usize = 16_000;
const MAX_TOOL_TEXT_CHARS: usize = 4_000;
pub(super) const MAX_TITLE_CHARS: usize = 120;
const MAX_FIRST_PROMPT_CHARS: usize = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CliSessionEngine {
    Claude,
    Codex,
}

impl CliSessionEngine {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    pub(super) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct ParsedToolCall {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) arguments: Value,
    pub(super) result: Option<String>,
    pub(super) error: Option<String>,
    pub(super) timestamp_ms: i64,
}

#[derive(Clone, Debug)]
pub(super) struct ParsedTurn {
    pub(super) prompt: String,
    pub(super) assistant_parts: Vec<String>,
    pub(super) reasoning_parts: Vec<String>,
    pub(super) tools: Vec<ParsedToolCall>,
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
    const PREFIXES: [&str; 11] = [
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
            "user" => {
                if record.get("isMeta").and_then(Value::as_bool) == Some(true) {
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
                    turns.push(ParsedTurn {
                        prompt: sanitize_text(&text, MAX_PROMPT_CHARS),
                        assistant_parts: Vec::new(),
                        reasoning_parts: Vec::new(),
                        tools: Vec::new(),
                        model: None,
                        started_at_ms: ts,
                        completed_at_ms: ts,
                    });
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
                        current
                            .assistant_parts
                            .push(sanitize_text(trimmed, MAX_REPLY_CHARS));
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
                                        current
                                            .assistant_parts
                                            .push(sanitize_text(trimmed, MAX_REPLY_CHARS));
                                    }
                                }
                            }
                            "thinking" => {
                                if let Some(thinking) =
                                    block.get("thinking").and_then(Value::as_str)
                                {
                                    let trimmed = thinking.trim();
                                    if !trimmed.is_empty() {
                                        current
                                            .reasoning_parts
                                            .push(sanitize_text(trimmed, MAX_REASONING_CHARS));
                                    }
                                }
                            }
                            "tool_use" => {
                                if current.tools.len() >= MAX_TOOLS_PER_TURN {
                                    continue;
                                }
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
                                let arguments = sanitize_json_value(
                                    block.get("input").cloned().unwrap_or(Value::Null),
                                    0,
                                );
                                current.tools.push(ParsedToolCall {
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
            turns.push(ParsedTurn {
                prompt: clean,
                assistant_parts: Vec::new(),
                reasoning_parts: Vec::new(),
                tools: Vec::new(),
                model: None,
                started_at_ms: ts,
                completed_at_ms: ts,
            });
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
            current.assistant_parts.push(clean);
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
                            let trimmed = text.trim();
                            if !trimmed.is_empty() {
                                if let Some(current) = turns.last_mut() {
                                    current
                                        .reasoning_parts
                                        .push(sanitize_text(trimmed, MAX_REASONING_CHARS));
                                }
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
                            let joined: Vec<&str> = summary
                                .iter()
                                .filter_map(|item| item.get("text").and_then(Value::as_str))
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .collect();
                            if !joined.is_empty() {
                                if let Some(current) = turns.last_mut() {
                                    current.reasoning_parts.push(sanitize_text(
                                        &joined.join("\n"),
                                        MAX_REASONING_CHARS,
                                    ));
                                }
                            }
                        }
                    }
                    "function_call" | "custom_tool_call" | "local_shell_call" => {
                        let turn_idx = turns.len();
                        let Some(current) = turns.last_mut() else {
                            continue;
                        };
                        if current.tools.len() >= MAX_TOOLS_PER_TURN {
                            continue;
                        }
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
                        current.tools.push(ParsedToolCall {
                            id: call_id,
                            name: sanitize_text(name, 128),
                            arguments: sanitize_json_value(parsed_args, 0),
                            result: None,
                            error: None,
                            timestamp_ms: ts,
                        });
                        current.completed_at_ms = current.completed_at_ms.max(ts);
                    }
                    "function_call_output" | "custom_tool_call_output" => {
                        let call_id = payload.get("call_id").and_then(Value::as_str).unwrap_or("");
                        let raw_out = payload
                            .get("output")
                            .map(|v| {
                                v.as_str()
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| v.to_string())
                            })
                            .unwrap_or_default();
                        let cleaned = sanitize_text(&raw_out, MAX_TOOL_TEXT_CHARS);
                        if let Some(current) = turns.last_mut() {
                            if let Some(tool) = current.tools.iter_mut().find(|t| t.id == call_id) {
                                if !cleaned.is_empty() {
                                    tool.result = Some(cleaned);
                                }
                                current.completed_at_ms = current.completed_at_ms.max(ts);
                            }
                        }
                    }
                    _ => {}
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

    for tool in &turn.tools {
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
        events.push(json!({
            "run_id": run_id,
            "seq": seq,
            "kind": "tool_call",
            "timestamp": iso_from_ms(tool.timestamp_ms),
            "payload": payload,
        }));
        seq += 1;
    }

    let reasoning_joined = turn.reasoning_parts.join("\n\n");
    if !reasoning_joined.trim().is_empty() {
        events.push(json!({
            "run_id": run_id,
            "seq": seq,
            "kind": "reasoning_delta",
            "timestamp": completed_iso,
            "payload": {
                "delta": clip(&reasoning_joined, MAX_REASONING_CHARS),
            },
        }));
        seq += 1;
    }

    let reply_text = clip(&turn.assistant_parts.join("\n\n"), MAX_REPLY_CHARS);
    if !reply_text.trim().is_empty() {
        events.push(json!({
            "run_id": run_id,
            "seq": seq,
            "kind": "message",
            "timestamp": completed_iso,
            "payload": {
                "item_id": "answer",
                "text": reply_text,
            },
        }));
        seq += 1;
    }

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
