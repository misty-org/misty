use rusqlite::{params, Connection, OptionalExtension};

use serde_json::Value;





const KEPT_DAYS: i64 = 90;
const MAX_STEPS: i64 = 2000;
const MAX_TEXT: usize = 400;
const MAX_DEPTH: usize = 8;

fn clip(text: &str) -> String {
    text.trim().chars().take(MAX_TEXT).collect()
}

fn as_object(value: &Value) -> Option<Value> {
    match value {
        Value::Object(_) => Some(value.clone()),
        Value::String(text) if text.trim_start().starts_with('{') => {
            serde_json::from_str(text).ok()
        }
        _ => None,
    }
}

fn tool_name(raw: &str) -> String {
    let name = raw.trim();
    let plain = !name.is_empty()
        && name.len() <= 80
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | ':'));
    if plain {
        name.to_owned()
    } else {
        "shell".to_owned()
    }
}

fn target_of(args: &Value) -> String {
    let args = as_object(args).unwrap_or(Value::Null);
    if let (Some(app), Some(tool)) = (args["app"].as_str(), args["tool"].as_str()) {
        return clip(&crate::apps::mcp::step_line(app, tool, &args["input"]));
    }
    ["file_path", "path", "notebook_path", "url", "href"]
        .iter()
        .find_map(|key| args[*key].as_str().filter(|text| !text.trim().is_empty()))
        .map(clip)
        .unwrap_or_default()
}

fn page_of(result: &Value) -> (String, String) {
    let Some(mut result) = as_object(result) else {
        return Default::default();
    };
    if let Some(inner) = result["content"]
        .as_array()
        .and_then(|parts| parts.iter().find_map(|part| as_object(&part["text"])))
    {
        result = inner;
    }
    let page = if result["page"].is_object() {
        &result["page"]
    } else {
        &result
    };
    let text = |key: &str| page[key].as_str().map(clip).unwrap_or_default();
    let url = text("url");
    if url.starts_with("http://") || url.starts_with("https://") {
        (url, text("title"))
    } else {
        Default::default()
    }
}

pub(super) fn root_of(connection: &Connection, run_id: &str) -> rusqlite::Result<(String, bool)> {
    let mut current = run_id.to_owned();
    for _ in 0..MAX_DEPTH {
        let parent: Option<String> = connection
            .query_row(
                "SELECT parent_run_id FROM agent_run_parents WHERE run_id = ?1",
                params![current],
                |row| row.get(0),
            )
            .optional()?;
        match parent {
            Some(parent) => current = parent,
            None => break,
        }
    }
    let nested = current != run_id;
    Ok((current, nested))
}

pub(super) fn record_start(
    connection: &Connection,
    run_id: &str,
    parent_run_id: &str,
    now: i64,
) -> rusqlite::Result<()> {
    if !parent_run_id.is_empty() {
        connection.execute(
            "INSERT OR IGNORE INTO agent_run_parents (run_id, parent_run_id, at) VALUES (?1, ?2, ?3)",
            params![run_id, parent_run_id, now],
        )?;
        return Ok(());
    }
    let oldest = now - KEPT_DAYS * 24 * 60 * 60 * 1000;
    connection.execute("DELETE FROM agent_run_steps WHERE at < ?1", params![oldest])?;
    connection.execute(
        "DELETE FROM agent_run_parents WHERE at < ?1",
        params![oldest],
    )?;
    super::browser_log::prune(connection, oldest)?;
    Ok(())
}

pub(super) fn record_event(
    connection: &Connection,
    run_id: &str,
    event: &Value,
    now: i64,
) -> rusqlite::Result<()> {
    let kind = event["type"].as_str().unwrap_or("");
    if !matters(kind) {
        return Ok(());
    }
    let (root, nested_run) = root_of(connection, run_id)?;
    let account: Option<String> = connection
        .query_row(
            "SELECT account FROM agent_run_ledger WHERE run_id = ?1",
            params![root],
            |row| row.get(0),
        )
        .optional()?;
    let Some(account) = account else {
        return Ok(());
    };
    let call = event["toolCallId"].as_str().unwrap_or("");
    let call_id = format!("{run_id}:{call}");
    match kind {
        "tool.started" => {
            let tool = event["toolName"].as_str().unwrap_or("").trim();
            if tool.is_empty() {
                return Ok(());
            }
            let known: Option<i64> = connection
                .query_row(
                    "SELECT seq FROM agent_run_steps WHERE run_id = ?1 AND call_id = ?2",
                    params![root, call_id],
                    |row| row.get(0),
                )
                .optional()?;
            let target = match event["path"].as_str().filter(|path| !path.is_empty()) {
                Some(path) => clip(path),
                None => target_of(&event["args"]),
            };
            if let Some(seq) = known {
                if !target.is_empty() {
                    connection.execute(
                        "UPDATE agent_run_steps SET target = ?3 WHERE run_id = ?1 AND seq = ?2 AND target = ''",
                        params![root, seq, target],
                    )?;
                }
                return Ok(());
            }
            let next: i64 = connection.query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM agent_run_steps WHERE run_id = ?1",
                params![root],
                |row| row.get(0),
            )?;
            if next > MAX_STEPS {
                return Ok(());
            }
            let nested = nested_run
                || event["parentToolCallId"]
                    .as_str()
                    .is_some_and(|id| !id.is_empty());
            connection.execute(
                "INSERT INTO agent_run_steps
                     (run_id, seq, account, call_id, at, tool, target, state, nested)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'running', ?8)",
                params![
                    root,
                    next,
                    account,
                    call_id,
                    now,
                    tool_name(tool),
                    target,
                    nested
                ],
            )?;
        }
        "tool.completed" | "tool.failed" => {
            let state = if kind == "tool.failed" {
                "failed"
            } else {
                "completed"
            };
            let (url, title) = page_of(&event["result"]);
            let target = target_of(&event["args"]);
            let duration = event["durationMs"].as_i64().unwrap_or(0).max(0);
            connection.execute(
                "UPDATE agent_run_steps SET state = ?3,
                     duration_ms = CASE WHEN ?4 > 0 THEN ?4 ELSE MAX(?5 - at, 0) END,
                     target = CASE WHEN ?6 <> '' THEN ?6 WHEN target = '' THEN ?7 ELSE target END,
                     title = CASE WHEN ?8 <> '' THEN ?8 ELSE title END
                 WHERE run_id = ?1 AND call_id = ?2",
                params![root, call_id, state, duration, now, url, target, title],
            )?;
        }
        _ => {
            let state = if kind == "invocation.completed" {
                "completed"
            } else {
                "failed"
            };
            connection.execute(
                "UPDATE agent_run_steps SET state = ?2, duration_ms = MAX(?3 - at, 0)
                 WHERE run_id = ?1 AND state = 'running' AND call_id LIKE ?4",
                params![root, state, now, format!("{run_id}:%")],
            )?;
        }
    }
    Ok(())
}

pub(super) fn matters(kind: &str) -> bool {
    matches!(
        kind,
        "tool.started"
            | "tool.completed"
            | "tool.failed"
            | "invocation.completed"
            | "invocation.failed"
            | "invocation.canceled"
    )
}

pub(crate) fn record_picture(
    connection: &Connection,
    run_id: &str,
    call: &str,
    picture: &str,
) -> rusqlite::Result<()> {
    let (root, _) = root_of(connection, run_id)?;
    connection.execute(
        "UPDATE agent_run_steps SET picture = ?3 WHERE run_id = ?1 AND call_id = ?2",
        params![root, format!("{run_id}:{call}"), clip(picture)],
    )?;
    Ok(())
}


