//! Full-text search across every saved agent chat (`conversation_turns` + `conversations`).

use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

const MAX_RESULTS: usize = 80;
const MAX_ROWS_SCANNED: usize = 4_000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSearchHit {
    pub conversation_id: String,
    pub workspace_id: String,
    pub engine_id: String,
    pub title: String,
    pub folder: String,
    pub turn_id: String,
    pub started_at: i64,
    pub role: String,
    pub snippet: String,
}

fn extract_turn_texts(document: &str) -> Vec<(&'static str, String)> {
    let Ok(val) = serde_json::from_str::<Value>(document) else {
        return if document.trim().is_empty() {
            Vec::new()
        } else {
            vec![("message", document.to_string())]
        };
    };
    let mut parts: Vec<(&'static str, String)> = Vec::new();
    // Standard turn JSON shapes: { prompt / userText / user / messages / blocks / text / assistant }
    for key in ["prompt", "userText", "input", "question"] {
        if let Some(s) = val
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            parts.push(("user", s.to_string()));
        }
    }
    if let Some(user) = val.get("user") {
        if let Some(s) = user.as_str().filter(|s| !s.trim().is_empty()) {
            parts.push(("user", s.to_string()));
        } else if let Some(s) = user
            .get("text")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            parts.push(("user", s.to_string()));
        } else if let Some(s) = user
            .get("content")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            parts.push(("user", s.to_string()));
        }
    }
    for key in ["reply", "assistantText", "output", "text", "summary"] {
        if let Some(s) = val
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            parts.push(("assistant", s.to_string()));
        }
    }
    if let Some(assistant) = val.get("assistant") {
        if let Some(s) = assistant.as_str().filter(|s| !s.trim().is_empty()) {
            parts.push(("assistant", s.to_string()));
        } else if let Some(s) = assistant
            .get("text")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            parts.push(("assistant", s.to_string()));
        } else if let Some(s) = assistant
            .get("content")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            parts.push(("assistant", s.to_string()));
        }
    }
    for arr_key in ["blocks", "parts", "messages", "items", "events"] {
        if let Some(arr) = val.get(arr_key).and_then(Value::as_array) {
            for item in arr {
                let role = match item.get("role").and_then(Value::as_str) {
                    Some("user") => "user",
                    _ => "assistant",
                };
                for text_key in ["text", "content", "markdown", "body", "message"] {
                    if let Some(s) = item
                        .get(text_key)
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                    {
                        parts.push((role, s.to_string()));
                    }
                }
            }
        }
    }
    if parts.is_empty() && !document.trim().is_empty() {
        parts.push(("message", document.to_string()));
    }
    parts
}

fn make_snippet(haystack: &str, needle_lower: &str) -> Option<String> {
    let lower = haystack.to_lowercase();
    let byte_idx = lower.find(needle_lower)?;
    // Map byte position safely to char boundaries on the original string.
    let char_start = lower[..byte_idx].chars().count();
    let needle_chars = needle_lower.chars().count();
    let chars: Vec<char> = haystack.chars().collect();
    let lo = char_start.saturating_sub(64);
    let hi = (char_start + needle_chars + 96).min(chars.len());
    let mut snippet: String = chars[lo..hi].iter().collect();
    snippet = snippet.split_whitespace().collect::<Vec<_>>().join(" ");
    if lo > 0 {
        snippet = format!("…{snippet}");
    }
    if hi < chars.len() {
        snippet.push('…');
    }
    Some(snippet)
}

pub fn search_turns_in_db(
    conn: &Connection,
    account: &str,
    query: &str,
    folder_prefix: Option<&str>,
    engine_id: Option<&str>,
    since_ms: Option<i64>,
    until_ms: Option<i64>,
    limit: usize,
) -> Result<Vec<ChatSearchHit>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let needle_lower = trimmed.to_lowercase();
    let max_hits = limit.clamp(1, MAX_RESULTS);
    let like_pattern = format!("%{}%", trimmed.replace('%', "\\%").replace('_', "\\_"));

    let mut stmt = conn
        .prepare(
            "SELECT t.conversation, c.workspace_id, c.engine_id, c.title, c.folder, t.id, t.started_at, t.document
             FROM conversation_turns t
             JOIN conversations c ON c.account = t.account AND c.id = t.conversation
             WHERE t.account = ?1
               AND c.forgotten = 0
               AND (?2 IS NULL OR t.started_at >= ?2)
               AND (?3 IS NULL OR t.started_at <= ?3)
               AND (?4 IS NULL OR c.engine_id = ?4)
               AND (t.document LIKE ?5 ESCAPE '\\' OR c.title LIKE ?5 ESCAPE '\\')
             ORDER BY t.started_at DESC
             LIMIT ?6",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(
            params![
                account,
                since_ms,
                until_ms,
                engine_id.filter(|s| !s.is_empty()),
                like_pattern,
                MAX_ROWS_SCANNED as i64,
            ],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, String>(7)?,
                ))
            },
        )
        .map_err(|e| e.to_string())?;

    let folder_filter = folder_prefix.map(str::trim).filter(|s| !s.is_empty());
    let mut hits = Vec::new();
    for row in rows {
        let Ok((
            conversation_id,
            workspace_id,
            engine_id,
            title,
            folder,
            turn_id,
            started_at,
            document,
        )) = row
        else {
            continue;
        };
        if let Some(prefix) = folder_filter {
            if !folder.starts_with(prefix) {
                continue;
            }
        }
        let mut matched: Option<(&'static str, String)> = None;
        for (role, text) in extract_turn_texts(&document) {
            if let Some(snippet) = make_snippet(&text, &needle_lower) {
                matched = Some((role, snippet));
                break;
            }
        }
        if matched.is_none() && title.to_lowercase().contains(&needle_lower) {
            let preview = extract_turn_texts(&document)
                .into_iter()
                .next()
                .map(|(_, s)| s.chars().take(140).collect::<String>())
                .unwrap_or_default();
            matched = Some(("title", preview));
        }
        if let Some((role, snippet)) = matched {
            hits.push(ChatSearchHit {
                conversation_id,
                workspace_id,
                engine_id,
                title,
                folder,
                turn_id,
                started_at,
                role: role.to_string(),
                snippet,
            });
            if hits.len() >= max_hits {
                break;
            }
        }
    }
    Ok(hits)
}

#[tauri::command]
pub async fn conversation_turns_search(
    webview: tauri::Webview,
    runtime: State<'_, MistyRuntime>,
    account: String,
    query: String,
    folder_prefix: Option<String>,
    engine_id: Option<String>,
    since_ms: Option<i64>,
    until_ms: Option<i64>,
    limit: Option<usize>,
) -> Result<Vec<ChatSearchHit>, String> {
    person_window(&webview)?;
    if account.trim().is_empty() || query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let store = runtime.environment.store();
    let max_hits = limit.unwrap_or(50);
    tokio::task::spawn_blocking(move || {
        let conn = store.connect().map_err(|e| e.to_string())?;
        search_turns_in_db(
            &conn,
            account.trim(),
            &query,
            folder_prefix.as_deref(),
            engine_id.as_deref(),
            since_ms,
            until_ms,
            max_hits,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}
