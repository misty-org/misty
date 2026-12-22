// The words of one running workspace agent, read from the CLI's own saved session.
// Misty names that session after the PTY when it starts the CLI, so the file is never
// searched for or chosen by the renderer. Read-only, and only its newest part.
#![allow(
    clippy::disallowed_methods,
    reason = "reads one session file of the CLI that Misty itself started"
)]
use super::{linked_path, mode_folder, person_window, ModeOwner, ELSEWHERE};
use serde::Serialize;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const TAIL: u64 = 4 * 1024 * 1024;
const MOST_MESSAGES: usize = 200;

#[derive(Serialize, Debug, PartialEq)]
pub struct SessionMessage {
    id: String,
    role: &'static str,
    text: String,
    at: String,
}

fn session_file(id: &str, folder: &Path) -> Option<PathBuf> {
    if !protocol::valid_agent_terminal_id(id) {
        return None;
    }
    let session = id.strip_prefix(protocol::AGENT_TERMINAL_PREFIX)?;
    let project: String = folder
        .to_str()?
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect();
    // Claude Code shortens and hashes longer names.
    if project.len() > 200 {
        return None;
    }
    let home = crate::engines::engine_home(Some("CLAUDE_CONFIG_DIR"), ".claude");
    Some(home.join("projects").join(project).join(format!("{session}.jsonl")))
}

fn tail(path: &Path) -> Option<String> {
    if !std::fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let start = length.saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(TAIL).read_to_end(&mut bytes).ok()?;
    if start > 0 {
        let line = bytes.iter().position(|byte| *byte == b'\n')?;
        bytes.drain(..=line);
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn words(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.trim().to_owned();
    }
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

// The CLI records its own notes about slash commands as if the person had typed them.
fn typed(text: &str) -> bool {
    !["<command-", "<local-command", "<bash-", "<system-reminder", "<task-notification"]
        .iter()
        .any(|tag| text.starts_with(tag))
}

fn messages(raw: &str) -> Vec<SessionMessage> {
    let mut found: Vec<SessionMessage> = Vec::new();
    for line in raw.lines() {
        // The CLI may still be writing the last line.
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if ["isSidechain", "isMeta", "isCompactSummary"]
            .iter()
            .any(|flag| row[*flag] == true)
            || row["message"]["model"] == "<synthetic>"
        {
            continue;
        }
        let role = match row["type"].as_str() {
            Some("user") => "user",
            Some("assistant") => "assistant",
            _ => continue,
        };
        let text = words(&row["message"]["content"]);
        if text.is_empty() || (role == "user" && !typed(&text)) {
            continue;
        }
        // One answer is saved in pieces, around the tools it used.
        if let Some(last) = found
            .last_mut()
            .filter(|last| role == "assistant" && last.role == role)
        {
            last.text.push_str("\n\n");
            last.text.push_str(&text);
            continue;
        }
        found.push(SessionMessage {
            id: row["uuid"].as_str().unwrap_or_default().to_owned(),
            role,
            text,
            at: row["timestamp"].as_str().unwrap_or_default().to_owned(),
        });
    }
    let extra = found.len().saturating_sub(MOST_MESSAGES);
    found.drain(..extra);
    found
}

/// Nothing while the CLI has saved no session under this terminal's name.
#[tauri::command]
pub async fn project_terminal_messages<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    mode_scope: String,
    id: String,
) -> Result<Option<Vec<SessionMessage>>, String> {
    person_window(&webview)?;
    let window = webview.label();
    let owner = ModeOwner::checked(window, &mode_scope).await?;
    let folder = mode_folder(window, &id, &owner)?;
    if folder.as_os_str().is_empty()
        || linked_path(&app, &owner.0, &folder.to_string_lossy()).await? != folder
    {
        return Err(ELSEWHERE.into());
    }
    let Some(path) = session_file(&id, &folder) else {
        return Ok(None);
    };
    let read = tokio::task::spawn_blocking(move || tail(&path).map(|raw| messages(&raw)))
        .await
        .map_err(|_| "Couldn't read this chat.")?;
    if mode_folder(window, &id, &owner)? != folder {
        return Err(ELSEWHERE.into());
    }
    Ok(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_what_was_said() {
        let raw = [
            r#"{"type":"user","uuid":"a","timestamp":"t1","message":{"role":"user","content":"hi"}}"#,
            r#"{"type":"assistant","uuid":"b","timestamp":"t2","message":{"content":[{"type":"text","text":"one"},{"type":"tool_use","name":"Bash"}]}}"#,
            r#"{"type":"user","uuid":"c","message":{"content":[{"type":"tool_result","content":"output"}]}}"#,
            r#"{"type":"assistant","uuid":"d","message":{"content":[{"type":"text","text":"two"}]}}"#,
            r#"{"type":"user","isMeta":true,"uuid":"e","message":{"content":"note"}}"#,
            r#"{"type":"user","uuid":"f","message":{"content":"<command-name>/model</command-name>"}}"#,
            r#"{"type":"assist"#,
        ]
        .join("\n");
        let said: Vec<_> = messages(&raw)
            .into_iter()
            .map(|message| (message.id, message.role, message.text))
            .collect();
        assert_eq!(
            said,
            [
                ("a".to_owned(), "user", "hi".to_owned()),
                ("b".to_owned(), "assistant", "one\n\ntwo".to_owned()),
            ]
        );
    }
}
