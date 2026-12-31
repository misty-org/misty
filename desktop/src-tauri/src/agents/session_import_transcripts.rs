//! Read-only transcript parsers for external agent tools that Misty does not resume natively:
//! - Gemini CLI (`~/.gemini/tmp/*/chats/*.json`)
//! - OpenCode (`~/.local/share/opencode/storage/session/**/*.json`)
//! - Cursor composer history (`state.vscdb` read-only SQLite)
//! - Cline (`saoudrizwan.claude-dev/tasks/*/ui_messages.json` / `api_conversation_history.json`)
//!
//! Security boundaries (`SECURITY.md`):
//! - Strictly read-only: never modifies external databases or session files.
//! - Rejects symlinks and path traversal outside each tool's canonical root.
//! - Scrubs every title, prompt, and reply through `redact_secrets`.

use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use misty_agents::engine::redact::{clip, redact_secrets};
use misty_core::files::fs;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::parse::{
    normalize_inline, now_ms, sanitize_text, ParsedSession, ParsedTurn, MAX_SESSION_FILE_BYTES,
    MAX_TITLE_CHARS,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CliSessionEngine {
    Claude,
    Codex,
    Gemini,
    OpenCode,
    Cursor,
    Cline,
}

impl CliSessionEngine {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
            Self::OpenCode => "opencode",
            Self::Cursor => "cursor",
            Self::Cline => "cline",
        }
    }

    pub(super) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            "gemini" => Some(Self::Gemini),
            "opencode" => Some(Self::OpenCode),
            "cursor" => Some(Self::Cursor),
            "cline" => Some(Self::Cline),
            _ => None,
        }
    }
}
use crate::agents::shared_folders::plain_path;

const MAX_TRANSCRIPT_FILES: usize = 150;
const MAX_PROMPT_CHARS: usize = 32_000;
const MAX_REPLY_CHARS: usize = 64_000;
const MAX_FIRST_PROMPT_CHARS: usize = 240;

fn app_support_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir().map(|h| h.join("Library").join("Application Support"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        dirs::config_dir()
    }
}

fn safe_dir(dir: PathBuf) -> Option<PathBuf> {
    let meta = fs::symlink_metadata(&dir).ok()?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return None;
    }
    fs::canonicalize(&dir).ok().map(|p| plain_path(&p))
}

fn mtime_ms(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or_else(now_ms)
}

pub(super) fn extra_transcript_root(engine: CliSessionEngine) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    match engine {
        CliSessionEngine::Gemini => safe_dir(home.join(".gemini").join("tmp")),
        CliSessionEngine::OpenCode => safe_dir(
            home.join(".local")
                .join("share")
                .join("opencode")
                .join("storage")
                .join("session"),
        ),
        CliSessionEngine::Cursor => {
            let support = app_support_dir()?;
            safe_dir(support.join("Cursor").join("User").join("globalStorage"))
        }
        CliSessionEngine::Cline => {
            let support = app_support_dir()?;
            safe_dir(
                support
                    .join("Code")
                    .join("User")
                    .join("globalStorage")
                    .join("saoudrizwan.claude-dev")
                    .join("tasks"),
            )
            .or_else(|| {
                safe_dir(
                    support
                        .join("Cursor")
                        .join("User")
                        .join("globalStorage")
                        .join("saoudrizwan.claude-dev")
                        .join("tasks"),
                )
            })
        }
        CliSessionEngine::Claude | CliSessionEngine::Codex => None,
    }
}

/// Resolves a relative `.json` path strictly inside `canonical_root`, rejecting symlinks and `..`.
pub(super) fn resolve_contained_json(
    canonical_root: &Path,
    relative_path: &str,
) -> Result<PathBuf, String> {
    let trimmed = relative_path.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.chars().any(char::is_control)
        || trimmed.contains('\\')
    {
        return Err("Invalid transcript path.".into());
    }
    let rel = Path::new(trimmed);
    if rel.is_absolute() {
        return Err("Transcript path must be relative.".into());
    }
    let mut normalized = PathBuf::new();
    for component in rel.components() {
        match component {
            Component::Normal(part) => normalized.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("Transcript path escapes its allowed folder.".into());
            }
        }
    }
    if normalized.extension().and_then(|e| e.to_str()) != Some("json") {
        return Err("Only .json transcript files can be imported here.".into());
    }
    let mut cursor = canonical_root.to_path_buf();
    for component in normalized.components() {
        if let Component::Normal(part) = component {
            cursor.push(part);
            let meta = fs::symlink_metadata(&cursor)
                .map_err(|_| "That transcript file is no longer available.".to_owned())?;
            if meta.file_type().is_symlink() {
                return Err("Symlinked transcript files cannot be imported.".into());
            }
        }
    }
    let real = fs::canonicalize(&cursor)
        .map(|p| plain_path(&p))
        .map_err(|_| "That transcript file is no longer available.".to_owned())?;
    if !real.starts_with(canonical_root) || !fs::is_file(&real) {
        return Err("Transcript path escapes its allowed folder.".into());
    }
    Ok(real)
}

pub(super) fn collect_json_under_root(
    canonical_root: &Path,
    max_depth: usize,
) -> Vec<(SystemTime, PathBuf)> {
    let mut out = Vec::new();
    collect_json_inner(canonical_root, canonical_root, max_depth, &mut out);
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    out.truncate(MAX_TRANSCRIPT_FILES);
    out
}

fn collect_json_inner(
    canonical_root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<(SystemTime, PathBuf)>,
) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(sym) = fs::symlink_metadata(&path) else {
            continue;
        };
        if sym.file_type().is_symlink() {
            continue;
        }
        if sym.is_dir() {
            if let Ok(real_dir) = fs::canonicalize(&path).map(|p| plain_path(&p)) {
                if real_dir.starts_with(canonical_root) {
                    collect_json_inner(canonical_root, &real_dir, depth - 1, out);
                }
            }
        } else if sym.is_file() && path.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(real_file) = fs::canonicalize(&path).map(|p| plain_path(&p)) {
                if real_file.starts_with(canonical_root) {
                    out.push((sym.modified().unwrap_or(UNIX_EPOCH), real_file));
                }
            }
        }
    }
}

fn extract_text_content(val: &Value) -> String {
    if let Some(s) = val.as_str() {
        return s.to_owned();
    }
    if let Some(arr) = val.as_array() {
        let parts: Vec<String> = arr
            .iter()
            .filter_map(|item| {
                item.as_str()
                    .map(str::to_owned)
                    .or_else(|| item.get("text").and_then(Value::as_str).map(str::to_owned))
            })
            .filter(|s| !s.trim().is_empty())
            .collect();
        return parts.join("\n");
    }
    if let Some(text) = val.get("text").and_then(Value::as_str) {
        return text.to_owned();
    }
    String::new()
}

fn build_turns_from_pairs(pairs: Vec<(String, String, i64)>) -> Vec<ParsedTurn> {
    pairs
        .into_iter()
        .filter(|(p, r, _)| !p.trim().is_empty() || !r.trim().is_empty())
        .map(|(prompt, reply, ts)| ParsedTurn {
            prompt: clip(&redact_secrets(prompt.trim()), MAX_PROMPT_CHARS),
            assistant_parts: if reply.trim().is_empty() {
                Vec::new()
            } else {
                vec![clip(&redact_secrets(reply.trim()), MAX_REPLY_CHARS)]
            },
            started_at_ms: ts,
            completed_at_ms: ts,
            ..ParsedTurn::default()
        })
        .collect()
}

fn finalize_parsed(
    session_id: String,
    cwd: Option<String>,
    title_hint: Option<String>,
    turns: Vec<ParsedTurn>,
    fallback_ts: i64,
) -> Result<ParsedSession, String> {
    if turns.is_empty() {
        return Err("Transcript contains no messages.".into());
    }
    let first_prompt = sanitize_text(&normalize_inline(&turns[0].prompt), MAX_FIRST_PROMPT_CHARS);
    let title = title_hint
        .map(|t| sanitize_text(&normalize_inline(&t), MAX_TITLE_CHARS))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| sanitize_text(&first_prompt, MAX_TITLE_CHARS));
    let created_at_ms = turns
        .first()
        .map(|t| t.started_at_ms)
        .unwrap_or(fallback_ts);
    let updated_at_ms = turns
        .last()
        .map(|t| t.completed_at_ms)
        .unwrap_or(fallback_ts);
    Ok(ParsedSession {
        session_id,
        cwd,
        title: if title.is_empty() {
            "Imported transcript".to_owned()
        } else {
            title
        },
        first_prompt,
        model: None,
        created_at_ms,
        updated_at_ms,
        turns,
        is_subagent: false,
    })
}

/// Parses a Gemini CLI chat JSON file (`~/.gemini/tmp/*/chats/*.json`).
pub(super) fn parse_gemini_transcript(path: &Path) -> Result<ParsedSession, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > MAX_SESSION_FILE_BYTES {
        return Err("Transcript file is too large.".into());
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let val: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let fallback_ts = mtime_ms(path);
    let session_id = val
        .get("sessionId")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "gemini".to_owned())
        });
    let cwd = val
        .get("cwd")
        .or_else(|| val.get("projectPath"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let messages = val
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| "Missing Gemini messages array.".to_owned())?;

    let mut pairs: Vec<(String, String, i64)> = Vec::new();
    let mut pending_prompt: Option<(String, i64)> = None;
    for msg in messages {
        let role = msg
            .get("type")
            .or_else(|| msg.get("role"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let body = msg
            .get("content")
            .map(extract_text_content)
            .unwrap_or_default();
        if role == "user" {
            if let Some((prev, ts)) = pending_prompt.take() {
                pairs.push((prev, String::new(), ts));
            }
            pending_prompt = Some((body, fallback_ts));
        } else if role == "gemini" || role == "assistant" || role == "model" {
            if let Some((prev, ts)) = pending_prompt.take() {
                pairs.push((prev, body, ts));
            } else {
                pairs.push(("".into(), body, fallback_ts));
            }
        }
    }
    if let Some((prev, ts)) = pending_prompt.take() {
        pairs.push((prev, String::new(), ts));
    }
    finalize_parsed(
        session_id,
        cwd,
        None,
        build_turns_from_pairs(pairs),
        fallback_ts,
    )
}

/// Parses an OpenCode session JSON file (`~/.local/share/opencode/storage/session/**/*.json`).
pub(super) fn parse_opencode_transcript(path: &Path) -> Result<ParsedSession, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > MAX_SESSION_FILE_BYTES {
        return Err("Transcript file is too large.".into());
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let val: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let fallback_ts = mtime_ms(path);
    let session_id = val
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "opencode".to_owned())
        });
    let cwd = val
        .get("directory")
        .or_else(|| val.get("cwd"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let title = val.get("title").and_then(Value::as_str).map(str::to_owned);

    let mut pairs: Vec<(String, String, i64)> = Vec::new();
    if let Some(messages) = val.get("messages").and_then(Value::as_array) {
        let mut pending: Option<String> = None;
        for msg in messages {
            let role = msg.get("role").and_then(Value::as_str).unwrap_or("");
            let content = msg
                .get("content")
                .or_else(|| msg.get("parts"))
                .map(extract_text_content)
                .unwrap_or_default();
            if role == "user" {
                if let Some(prev) = pending.take() {
                    pairs.push((prev, String::new(), fallback_ts));
                }
                pending = Some(content);
            } else if role == "assistant" {
                let prompt = pending.take().unwrap_or_default();
                pairs.push((prompt, content, fallback_ts));
            }
        }
        if let Some(prev) = pending.take() {
            pairs.push((prev, String::new(), fallback_ts));
        }
    } else if let Some(summary) = title.as_ref().filter(|t| !t.trim().is_empty()) {
        pairs.push((summary.clone(), String::new(), fallback_ts));
    }

    finalize_parsed(
        session_id,
        cwd,
        title,
        build_turns_from_pairs(pairs),
        fallback_ts,
    )
}

/// Parses a Cline task transcript (`ui_messages.json` or `api_conversation_history.json`).
pub(super) fn parse_cline_transcript(path: &Path) -> Result<ParsedSession, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > MAX_SESSION_FILE_BYTES {
        return Err("Transcript file is too large.".into());
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let val: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let fallback_ts = mtime_ms(path);
    let session_id = path
        .parent()
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cline".to_owned());

    let arr = val
        .as_array()
        .ok_or_else(|| "Cline transcript must be a JSON array.".to_owned())?;
    let mut pairs: Vec<(String, String, i64)> = Vec::new();
    let mut pending: Option<(String, i64)> = None;
    for item in arr {
        let ts = item
            .get("ts")
            .and_then(Value::as_i64)
            .unwrap_or(fallback_ts);
        if let Some(role) = item.get("role").and_then(Value::as_str) {
            let body = item
                .get("content")
                .map(extract_text_content)
                .unwrap_or_default();
            if role == "user" {
                if let Some((prev, pts)) = pending.take() {
                    pairs.push((prev, String::new(), pts));
                }
                pending = Some((body, ts));
            } else if role == "assistant" {
                let (prompt, pts) = pending.take().unwrap_or_else(|| (String::new(), ts));
                pairs.push((prompt, body, pts));
            }
        } else if let Some(say) = item.get("say").and_then(Value::as_str) {
            let body = item
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if say == "user_feedback" || say == "task" {
                if let Some((prev, pts)) = pending.take() {
                    pairs.push((prev, String::new(), pts));
                }
                pending = Some((body, ts));
            } else if say == "text" || say == "completion_result" {
                let (prompt, pts) = pending.take().unwrap_or_else(|| (String::new(), ts));
                pairs.push((prompt, body, pts));
            }
        }
    }
    if let Some((prev, pts)) = pending.take() {
        pairs.push((prev, String::new(), pts));
    }
    finalize_parsed(
        session_id,
        None,
        None,
        build_turns_from_pairs(pairs),
        fallback_ts,
    )
}

/// Reads Cursor composer sessions read-only from `state.vscdb` (`composerData:*`).
pub(super) fn discover_cursor_composer_sessions(
    global_storage_root: &Path,
) -> Vec<(String, ParsedSession)> {
    let db_path = global_storage_root.join("state.vscdb");
    let Ok(sym) = fs::symlink_metadata(&db_path) else {
        return Vec::new();
    };
    if sym.file_type().is_symlink() || !sym.is_file() {
        return Vec::new();
    }
    let fallback_ts = mtime_ms(&db_path);
    let Ok(conn) = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let Ok(mut stmt) = conn
        .prepare("SELECT key, value FROM cursorDiskKV WHERE key LIKE 'composerData:%' LIMIT 120")
    else {
        return out;
    };
    let Ok(rows) = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    }) else {
        return out;
    };
    for (key, raw_json) in rows.flatten() {
        if let Ok(parsed) = parse_cursor_composer_json(&key, &raw_json, fallback_ts) {
            out.push((key, parsed));
        }
    }
    out
}

pub(super) fn load_cursor_composer_session(
    global_storage_root: &Path,
    composer_key: &str,
) -> Result<ParsedSession, String> {
    if !composer_key.starts_with("composerData:") || composer_key.len() > 200 {
        return Err("Invalid Cursor composer key.".into());
    }
    let db_path = global_storage_root.join("state.vscdb");
    let sym = fs::symlink_metadata(&db_path)
        .map_err(|_| "Cursor database was not found on this computer.".to_owned())?;
    if sym.file_type().is_symlink() || !sym.is_file() {
        return Err("Cursor database path is not valid.".into());
    }
    let conn = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("Could not read Cursor database: {e}"))?;
    let raw: String = conn
        .query_row(
            "SELECT value FROM cursorDiskKV WHERE key = ?1",
            [composer_key],
            |row| row.get(0),
        )
        .map_err(|_| "That Cursor composer session is no longer available.".to_owned())?;
    parse_cursor_composer_json(composer_key, &raw, mtime_ms(&db_path))
}

pub(super) fn parse_cursor_composer_json(
    key: &str,
    raw_json: &str,
    fallback_ts: i64,
) -> Result<ParsedSession, String> {
    let val: Value = serde_json::from_str(raw_json).map_err(|e| e.to_string())?;
    let session_id = val
        .get("composerId")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| key.trim_start_matches("composerData:").to_owned());
    let title = val
        .get("name")
        .or_else(|| val.get("title"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let cwd = val
        .get("workspacePath")
        .or_else(|| val.get("cwd"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let conv = val
        .get("conversation")
        .and_then(Value::as_array)
        .ok_or_else(|| "Cursor composer record has no conversation.".to_owned())?;

    let mut pairs: Vec<(String, String, i64)> = Vec::new();
    let mut pending: Option<(String, i64)> = None;
    for msg in conv {
        let kind = msg.get("type").and_then(Value::as_i64).unwrap_or(0);
        let text = msg
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let ts = msg
            .get("timingInfo")
            .and_then(|t| t.get("clientStartTime"))
            .and_then(Value::as_i64)
            .unwrap_or(fallback_ts);
        if kind == 1 {
            if let Some((prev, pts)) = pending.take() {
                pairs.push((prev, String::new(), pts));
            }
            pending = Some((text, ts));
        } else if kind == 2 {
            let (prompt, pts) = pending.take().unwrap_or_else(|| (String::new(), ts));
            pairs.push((prompt, text, pts));
        }
    }
    if let Some((prev, pts)) = pending.take() {
        pairs.push((prev, String::new(), pts));
    }
    finalize_parsed(
        session_id,
        cwd,
        title,
        build_turns_from_pairs(pairs),
        fallback_ts,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gemini_opencode_cline_and_cursor_with_secret_redaction() {
        let dir = std::env::temp_dir().join(format!(
            "misty-transcript-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(dir.join("cline-task-1")).unwrap();

        let gemini_file = dir.join("gemini.json");
        std::fs::write(
            &gemini_file,
            r#"{"sessionId":"gem-1","cwd":"/tmp/demo","messages":[
                {"type":"user","content":"Check key sk-ant-api03-secret1234567890123456789012345"},
                {"type":"gemini","content":"Found issue in auth.rs"}
            ]}"#,
        )
        .unwrap();
        let gem = parse_gemini_transcript(&gemini_file).unwrap();
        assert_eq!(gem.session_id, "gem-1");
        assert_eq!(gem.turns.len(), 1);
        assert!(!gem.turns[0].prompt.contains("sk-ant-api03-secret"));

        let oc_file = dir.join("opencode.json");
        std::fs::write(
            &oc_file,
            r#"{"id":"oc-1","title":"Refactor router","directory":"/tmp/demo","messages":[
                {"role":"user","content":"Refactor router"},
                {"role":"assistant","content":"Done refactoring"}
            ]}"#,
        )
        .unwrap();
        let oc = parse_opencode_transcript(&oc_file).unwrap();
        assert_eq!(oc.session_id, "oc-1");
        assert_eq!(oc.turns.len(), 1);

        let cline_file = dir
            .join("cline-task-1")
            .join("api_conversation_history.json");
        std::fs::write(
            &cline_file,
            r#"[
                {"role":"user","content":[{"type":"text","text":"Fix bug with token ghp_1234567890abcdef1234567890abcdef1234"}]},
                {"role":"assistant","content":"Fixed safely"}
            ]"#,
        )
        .unwrap();
        let cline = parse_cline_transcript(&cline_file).unwrap();
        assert_eq!(cline.session_id, "cline-task-1");
        assert!(!cline.turns[0].prompt.contains("ghp_1234567890"));

        let cur = parse_cursor_composer_json(
            "composerData:cur-9",
            r#"{"composerId":"cur-9","name":"Polish UI","conversation":[
                {"type":1,"text":"Add sidebar card"},
                {"type":2,"text":"Added MigrationCard"}
            ]}"#,
            1_700_000_000_000,
        )
        .unwrap();
        assert_eq!(cur.session_id, "cur-9");
        assert_eq!(cur.title, "Polish UI");
        assert_eq!(cur.turns.len(), 1);

        // Path traversal rejection test
        assert!(resolve_contained_json(&dir, "../outside.json").is_err());
        assert!(resolve_contained_json(&dir, "/etc/passwd").is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
