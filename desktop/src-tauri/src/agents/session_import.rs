//! Import local Claude Code (`~/.claude/projects/**/*.jsonl`) and Codex
//! (`~/.codex/sessions/**/*.jsonl`) transcripts into Misty's local SQLite conversation store
//! (`conversations`, `conversation_turns`, and `engine_sessions`).
//!
//! Security boundaries (`SECURITY.md`):
//! - Only reads transcripts strictly inside the signed-in OS user's `~/.claude/projects` and
//!   `~/.codex/sessions` roots; path traversal, absolute paths, and symlinks escaping those roots
//!   are rejected.
//! - Redacts known secrets (`redact_secrets`) from every title, prompt, reply, reasoning summary,
//!   and tool call before returning previews or persisting turns.
//! - Never reads or imports credentials, API keys, or environment files, and never silently grants
//!   unlinked filesystem folders into `project_folders`.

#[path = "session_import_parse.rs"]
mod parse;
#[path = "session_import_record.rs"]
pub mod record;
#[path = "session_import_setup.rs"]
pub mod setup;
#[cfg(test)]
#[path = "session_import_tests.rs"]
mod tests;
#[path = "session_import_transcripts.rs"]
mod transcripts;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use misty_core::storage::store::Store;
use rusqlite::{params, TransactionBehavior};
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use crate::agents::recent_folders::{
    cli_session_roots, collect_jsonl_under_root, resolve_contained_jsonl, CliSessionRoots,
};
use crate::agents::run_control::windows::account_of_window;
use crate::agents::shared_folders::{check_root, plain_path};
use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

pub use parse::CliSessionEngine;
use parse::{
    build_conversation_turn_json, normalize_inline, now_ms, parse_session_file, sanitize_text,
    valid_session_id, MAX_TITLE_CHARS,
};

const MAX_DISCOVER_FILES_PER_ENGINE: usize = 300;
const MAX_DISCOVER_RESULTS: usize = 400;
const MAX_IMPORT_ITEMS: usize = 100;
const HYDRATE_TURN_PAGE: usize = 30;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredCliSession {
    pub engine: CliSessionEngine,
    pub session_id: String,
    pub relative_path: String,
    pub folder: String,
    pub folder_name: String,
    pub folder_exists: bool,
    pub folder_linked: bool,
    pub is_git: bool,
    /// The main checkout, when the folder is a worktree or the main checkout itself. Its chats belong together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    pub title: String,
    pub first_prompt: String,
    pub turn_count: usize,
    pub message_count: usize,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub already_imported: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing_conversation_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDiscoverResponse {
    pub sessions: Vec<DiscoveredCliSession>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSessionItem {
    pub engine: String,
    pub session_id: String,
    pub relative_path: String,
    #[serde(default)]
    pub target_folder: Option<String>,
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSessionsRequest {
    #[serde(default)]
    pub account: Option<String>,
    /// Joins everything brought in together, so it can be undone together.
    #[serde(default)]
    pub import_id: Option<String>,
    pub items: Vec<ImportSessionItem>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedSessionResult {
    pub ok: bool,
    pub engine: String,
    pub session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    pub title: String,
    pub folder: String,
    pub turn_count: usize,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub already_existed: bool,
    pub resumable_native_session: bool,
    pub turns: Vec<String>,
    pub has_older: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSessionsResponse {
    pub results: Vec<ImportedSessionResult>,
    pub imported_count: usize,
    pub skipped_count: usize,
    pub failed_count: usize,
}

fn relative_slash_path(root: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(root).ok()?;
    let parts: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(p) => Some(p.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn inspect_folder(
    raw_folder: &str,
    protected: &[PathBuf],
    home: Option<&Path>,
    linked_folders: &[PathBuf],
) -> (String, String, bool, bool, bool) {
    let trimmed = raw_folder.trim();
    if trimmed.is_empty() {
        return (String::new(), String::new(), false, false, false);
    }
    let candidate = Path::new(trimmed);
    let (normalized, exists, is_git) = match misty_core::files::looks::chosen_folder(candidate) {
        Ok(chosen) if chosen.is_folder => {
            let real = plain_path(&chosen.real);
            let safe = check_root(&real, protected, home).is_ok();
            if safe {
                let git = misty_core::files::looks::chosen_folder(&real.join(".git")).is_ok();
                (real.to_string_lossy().into_owned(), true, git)
            } else {
                (trimmed.to_owned(), false, false)
            }
        }
        _ => (trimmed.to_owned(), false, false),
    };
    let normalized_path = Path::new(&normalized);
    let linked = exists
        && linked_folders
            .iter()
            .any(|root| crate::engines::store::within(normalized_path, root));
    let folder_name = normalized_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| normalized.clone());
    (normalized, folder_name, exists, linked, is_git)
}

fn load_existing_imports(
    store: &Store,
    account: &str,
) -> Result<HashMap<(String, String), String>, String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT e.engine, e.session_id, e.conversation_id
             FROM engine_sessions e
             LEFT JOIN conversations c
               ON c.account = e.account AND c.id = e.conversation_id
             WHERE e.account = ?1 AND COALESCE(c.forgotten, 0) = 0",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([account], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut map = HashMap::new();
    for row in rows.flatten() {
        map.insert((row.0, row.1), row.2);
    }
    Ok(map)
}

fn load_turns_page(
    store: &Store,
    account: &str,
    conversation_id: &str,
) -> Result<(Vec<String>, bool), String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT document FROM conversation_turns
             WHERE account = ?1 AND conversation = ?2
             ORDER BY started_at DESC, id DESC LIMIT ?3",
        )
        .map_err(|e| e.to_string())?;
    let mut turns = stmt
        .query_map(
            params![account, conversation_id, (HYDRATE_TURN_PAGE + 1) as i64],
            |row| row.get::<_, String>(0),
        )
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<String>>>()
        .map_err(|e| e.to_string())?;
    let has_older = turns.len() > HYDRATE_TURN_PAGE;
    turns.truncate(HYDRATE_TURN_PAGE);
    turns.reverse();
    Ok((turns, has_older))
}

fn resolve_window_account(
    webview: &tauri::Webview,
    requested: Option<String>,
) -> Result<String, String> {
    person_window(webview)?;
    let window_account = account_of_window(webview.label())
        .filter(|a| !a.trim().is_empty())
        .ok_or_else(|| "Sign in to import sessions.".to_owned())?;
    if let Some(asked) = requested
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        if asked != window_account {
            return Err("Requested account does not match the active window.".into());
        }
    }
    Ok(window_account)
}

fn discover_sessions_blocking(
    store: &Store,
    account: &str,
    protected: &[PathBuf],
    engines: &HashSet<CliSessionEngine>,
    limit: usize,
) -> Result<SessionDiscoverResponse, String> {
    let roots = cli_session_roots();
    let home = dirs::home_dir();
    let existing = load_existing_imports(store, account)?;
    let linked_folders = crate::engines::store::folders_of(store, account).unwrap_or_default();

    let mut sessions = Vec::new();
    let mut warnings = Vec::new();
    let mut seen_keys: HashSet<(CliSessionEngine, String)> = HashSet::new();

    let mut scan_engine = |engine: CliSessionEngine, root: Option<&Path>, depth: usize| {
        if !engines.contains(&engine) {
            return;
        }
        let Some(root) = root else {
            return;
        };
        let files = collect_jsonl_under_root(root, depth, MAX_DISCOVER_FILES_PER_ENGINE, true);
        let mut unreadable = 0usize;
        for (_, path) in files {
            let Some(rel) = relative_slash_path(root, &path) else {
                continue;
            };
            let parsed = match parse_session_file(engine, &path) {
                Ok(parsed) => parsed,
                Err(_) => {
                    unreadable += 1;
                    continue;
                }
            };
            if parsed.is_subagent || parsed.turns.is_empty() {
                continue;
            }
            if !seen_keys.insert((engine, parsed.session_id.clone())) {
                continue;
            }
            let (folder, folder_name, folder_exists, folder_linked, is_git) = inspect_folder(
                parsed.cwd.as_deref().unwrap_or(""),
                protected,
                home.as_deref(),
                &linked_folders,
            );
            let repository = Some(Path::new(&folder))
                .filter(|_| folder_exists && is_git)
                .and_then(misty_core::files::looks::repository_folder)
                .map(|main| plain_path(&main))
                .filter(|main| check_root(main, protected, home.as_deref()).is_ok())
                .map(|main| main.to_string_lossy().into_owned());
            let existing_conversation_id = existing
                .get(&(engine.as_str().to_owned(), parsed.session_id.clone()))
                .cloned();
            let message_count = parsed
                .turns
                .iter()
                .map(|turn| 1 + usize::from(!turn.assistant_parts.is_empty()))
                .sum();
            sessions.push(DiscoveredCliSession {
                engine,
                session_id: parsed.session_id,
                relative_path: rel,
                folder,
                folder_name,
                folder_exists,
                folder_linked,
                is_git,
                repository,
                title: parsed.title,
                first_prompt: parsed.first_prompt,
                turn_count: parsed.turns.len(),
                message_count,
                created_at_ms: parsed.created_at_ms,
                updated_at_ms: parsed.updated_at_ms,
                model: parsed.model,
                already_imported: existing_conversation_id.is_some(),
                existing_conversation_id,
            });
        }
        if unreadable > 0 {
            let label = match engine {
                CliSessionEngine::Claude => "Claude Code",
                CliSessionEngine::Codex => "Codex",
                CliSessionEngine::Gemini => "Gemini CLI",
                CliSessionEngine::OpenCode => "OpenCode",
                CliSessionEngine::Cursor => "Cursor",
                CliSessionEngine::Cline => "Cline",
            };
            warnings.push(format!(
                "Skipped {unreadable} unreadable {label} session {}.",
                if unreadable == 1 { "file" } else { "files" }
            ));
        }
    };

    scan_engine(
        CliSessionEngine::Claude,
        roots.claude_projects.as_deref(),
        3,
    );
    scan_engine(CliSessionEngine::Codex, roots.codex_sessions.as_deref(), 4);

    // Read-only transcript sources (Gemini CLI, OpenCode, Cline, Cursor composer history)
    let mut push_readonly =
        |engine: CliSessionEngine, rel: String, parsed: parse::ParsedSession| {
            if parsed.turns.is_empty() || !seen_keys.insert((engine, parsed.session_id.clone())) {
                return;
            }
            let (folder, folder_name, folder_exists, folder_linked, is_git) = inspect_folder(
                parsed.cwd.as_deref().unwrap_or(""),
                protected,
                home.as_deref(),
                &linked_folders,
            );
            let repository = Some(Path::new(&folder))
                .filter(|_| folder_exists && is_git)
                .and_then(misty_core::files::looks::repository_folder)
                .map(|main| plain_path(&main))
                .filter(|main| check_root(main, protected, home.as_deref()).is_ok())
                .map(|main| main.to_string_lossy().into_owned());
            let existing_conversation_id = existing
                .get(&(engine.as_str().to_owned(), parsed.session_id.clone()))
                .cloned();
            let message_count = parsed
                .turns
                .iter()
                .map(|turn| 1 + usize::from(!turn.assistant_parts.is_empty()))
                .sum();
            sessions.push(DiscoveredCliSession {
                engine,
                session_id: parsed.session_id,
                relative_path: rel,
                folder,
                folder_name,
                folder_exists,
                folder_linked,
                is_git,
                repository,
                title: parsed.title,
                first_prompt: parsed.first_prompt,
                turn_count: parsed.turns.len(),
                message_count,
                created_at_ms: parsed.created_at_ms,
                updated_at_ms: parsed.updated_at_ms,
                model: parsed.model,
                already_imported: existing_conversation_id.is_some(),
                existing_conversation_id,
            });
        };

    for (engine, depth) in [
        (CliSessionEngine::Gemini, 4usize),
        (CliSessionEngine::OpenCode, 4usize),
        (CliSessionEngine::Cline, 3usize),
    ] {
        if !engines.contains(&engine) {
            continue;
        }
        let Some(root) = transcripts::extra_transcript_root(engine) else {
            continue;
        };
        for (_, path) in transcripts::collect_json_under_root(&root, depth) {
            let Some(rel) = relative_slash_path(&root, &path) else {
                continue;
            };
            let parsed = match engine {
                CliSessionEngine::Gemini => transcripts::parse_gemini_transcript(&path),
                CliSessionEngine::OpenCode => transcripts::parse_opencode_transcript(&path),
                CliSessionEngine::Cline => transcripts::parse_cline_transcript(&path),
                _ => continue,
            };
            if let Ok(parsed) = parsed {
                push_readonly(engine, rel, parsed);
            }
        }
    }

    if engines.contains(&CliSessionEngine::Cursor) {
        if let Some(cursor_root) = transcripts::extra_transcript_root(CliSessionEngine::Cursor) {
            for (composer_key, parsed) in
                transcripts::discover_cursor_composer_sessions(&cursor_root)
            {
                push_readonly(CliSessionEngine::Cursor, composer_key, parsed);
            }
        }
    }

    sessions.sort_by(|a, b| {
        b.updated_at_ms
            .cmp(&a.updated_at_ms)
            .then_with(|| a.session_id.cmp(&b.session_id))
    });
    sessions.truncate(limit.clamp(1, MAX_DISCOVER_RESULTS));

    Ok(SessionDiscoverResponse { sessions, warnings })
}

fn import_one_item(
    store: &Store,
    account: &str,
    roots: &CliSessionRoots,
    protected: &[PathBuf],
    home: Option<&Path>,
    existing: &mut HashMap<(String, String), String>,
    item: &ImportSessionItem,
) -> ImportedSessionResult {
    let fail = |message: String| ImportedSessionResult {
        ok: false,
        engine: item.engine.clone(),
        session_id: item.session_id.clone(),
        conversation_id: None,
        title: item.title.clone().unwrap_or_default(),
        folder: item.target_folder.clone().unwrap_or_default(),
        turn_count: 0,
        created_at_ms: 0,
        updated_at_ms: 0,
        already_existed: false,
        resumable_native_session: false,
        turns: Vec::new(),
        has_older: false,
        error: Some(message),
    };

    let Some(engine) = CliSessionEngine::parse(&item.engine) else {
        return fail("Unsupported agent session source.".into());
    };
    let parsed = match engine {
        CliSessionEngine::Claude | CliSessionEngine::Codex => {
            let root = match engine {
                CliSessionEngine::Claude => roots.claude_projects.as_deref(),
                CliSessionEngine::Codex => roots.codex_sessions.as_deref(),
                _ => None,
            };
            let Some(root) = root else {
                return fail("Session directory was not found on this computer.".into());
            };
            let file_path = match resolve_contained_jsonl(root, &item.relative_path) {
                Ok(path) => path,
                Err(error) => return fail(error),
            };
            match parse_session_file(engine, &file_path) {
                Ok(parsed) => parsed,
                Err(error) => return fail(error),
            }
        }
        CliSessionEngine::Gemini | CliSessionEngine::OpenCode | CliSessionEngine::Cline => {
            let Some(root) = transcripts::extra_transcript_root(engine) else {
                return fail("Transcript directory was not found on this computer.".into());
            };
            let file_path = match transcripts::resolve_contained_json(&root, &item.relative_path) {
                Ok(path) => path,
                Err(error) => return fail(error),
            };
            let parsed_res = match engine {
                CliSessionEngine::Gemini => transcripts::parse_gemini_transcript(&file_path),
                CliSessionEngine::OpenCode => transcripts::parse_opencode_transcript(&file_path),
                CliSessionEngine::Cline => transcripts::parse_cline_transcript(&file_path),
                _ => unreachable!(),
            };
            match parsed_res {
                Ok(parsed) => parsed,
                Err(error) => return fail(error),
            }
        }
        CliSessionEngine::Cursor => {
            let Some(root) = transcripts::extra_transcript_root(CliSessionEngine::Cursor) else {
                return fail("Cursor storage was not found on this computer.".into());
            };
            match transcripts::load_cursor_composer_session(&root, &item.relative_path) {
                Ok(parsed) => parsed,
                Err(error) => return fail(error),
            }
        }
    };
    if parsed.turns.is_empty() {
        return fail("This session has no messages to import.".into());
    }

    let key = (engine.as_str().to_owned(), parsed.session_id.clone());
    let title = item
        .title
        .as_deref()
        .map(normalize_inline)
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_text(&s, MAX_TITLE_CHARS))
        .unwrap_or_else(|| parsed.title.clone());

    let raw_target = item
        .target_folder
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(parsed.cwd.as_deref())
        .unwrap_or("");
    let effective_folder = if raw_target.is_empty() {
        String::new()
    } else if let Ok(chosen) = misty_core::files::looks::chosen_folder(Path::new(raw_target)) {
        let real = plain_path(&chosen.real);
        if chosen.is_folder && check_root(&real, protected, home).is_ok() {
            real.to_string_lossy().into_owned()
        } else {
            raw_target.to_owned()
        }
    } else {
        raw_target.to_owned()
    };

    if let Some(existing_conv_id) = existing.get(&key).cloned() {
        let (turns, has_older) = load_turns_page(store, account, &existing_conv_id)
            .unwrap_or_else(|_| (Vec::new(), false));
        return ImportedSessionResult {
            ok: true,
            engine: engine.as_str().to_owned(),
            session_id: parsed.session_id,
            conversation_id: Some(existing_conv_id),
            title,
            folder: effective_folder,
            turn_count: parsed.turns.len(),
            created_at_ms: parsed.created_at_ms,
            updated_at_ms: parsed.updated_at_ms,
            already_existed: true,
            resumable_native_session: true,
            turns,
            has_older,
            error: None,
        };
    }

    let conversation_id = format!("bthr_{}", &Uuid::new_v4().simple().to_string()[..16]);
    let workspace_id = item
        .workspace_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control))
        .unwrap_or(&conversation_id)
        .to_owned();

    let built_turns: Vec<(String, i64, String)> = parsed
        .turns
        .iter()
        .enumerate()
        .map(|(index, turn)| {
            build_conversation_turn_json(
                account,
                &conversation_id,
                &workspace_id,
                engine,
                index,
                turn,
            )
        })
        .collect();

    let same_original_folder = parsed.cwd.as_deref().is_some_and(|orig| {
        !effective_folder.is_empty()
            && crate::engines::thread_turns::folders_match(orig, &effective_folder)
    });
    let persist_native_session = valid_session_id(&parsed.session_id)
        && !effective_folder.is_empty()
        && match engine {
            CliSessionEngine::Claude => same_original_folder,
            CliSessionEngine::Codex => true,
            CliSessionEngine::Gemini
            | CliSessionEngine::OpenCode
            | CliSessionEngine::Cursor
            | CliSessionEngine::Cline => false,
        };

    let write_res = (|| -> Result<(), String> {
        let mut conn = store.connect().map_err(|e| e.to_string())?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO conversations (account, id, workspace_id, engine_id, title, folder)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(account, id) DO UPDATE SET
                workspace_id = excluded.workspace_id,
                engine_id = excluded.engine_id,
                title = excluded.title,
                folder = excluded.folder,
                forgotten = 0",
            params![
                account,
                conversation_id,
                workspace_id,
                engine.as_str(),
                title,
                effective_folder,
            ],
        )
        .map_err(|e| e.to_string())?;

        for (turn_id, started_at, document) in &built_turns {
            tx.execute(
                "INSERT INTO conversation_turns (account, conversation, id, state, started_at, document)
                 VALUES (?1, ?2, ?3, 'completed', ?4, ?5)
                 ON CONFLICT(account, conversation, id) DO UPDATE SET
                    state = excluded.state,
                    document = excluded.document,
                    change = conversation_turns.change + 1
                 WHERE conversation_turns.document <> excluded.document",
                params![account, conversation_id, turn_id, started_at, document],
            )
            .map_err(|e| e.to_string())?;
        }

        if persist_native_session {
            // The session goes on as it is, and its agent knows everything that was just brought in.
            tx.execute(
                "INSERT INTO engine_sessions
                    (account, conversation_id, engine, session_id, folder, updated_at, seen_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
                 ON CONFLICT(account, conversation_id, engine) DO UPDATE SET
                    session_id = excluded.session_id,
                    folder = excluded.folder,
                    updated_at = excluded.updated_at,
                    seen_at = excluded.seen_at",
                params![
                    account,
                    conversation_id,
                    engine.as_str(),
                    parsed.session_id,
                    effective_folder,
                    now_ms(),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    })();

    if let Err(error) = write_res {
        return fail(format!("Could not save imported session: {error}"));
    }

    if persist_native_session {
        existing.insert(key, conversation_id.clone());
    }

    let has_older = built_turns.len() > HYDRATE_TURN_PAGE;
    let start_index = built_turns.len().saturating_sub(HYDRATE_TURN_PAGE);
    let recent_turns: Vec<String> = built_turns[start_index..]
        .iter()
        .map(|(_, _, doc)| doc.clone())
        .collect();

    ImportedSessionResult {
        ok: true,
        engine: engine.as_str().to_owned(),
        session_id: parsed.session_id,
        conversation_id: Some(conversation_id),
        title,
        folder: effective_folder,
        turn_count: built_turns.len(),
        created_at_ms: parsed.created_at_ms,
        updated_at_ms: parsed.updated_at_ms,
        already_existed: false,
        resumable_native_session: persist_native_session,
        turns: recent_turns,
        has_older,
        error: None,
    }
}

/// Scans the signed-in user's local `~/.claude/projects` and `~/.codex/sessions` JSONL transcripts
/// and returns session metadata, folder status, and whether each session is already in Misty.
#[tauri::command]
pub async fn agent_sessions_discover(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
    engines: Option<Vec<String>>,
    limit: Option<usize>,
) -> Result<SessionDiscoverResponse, String> {
    let account = resolve_window_account(&webview, account)?;
    let store = state.environment.store();
    let protected = vec![state.environment.misty_dir()];
    let mut engine_filter = HashSet::new();
    match engines {
        Some(list) if !list.is_empty() => {
            for raw in list {
                if let Some(engine) = CliSessionEngine::parse(&raw) {
                    engine_filter.insert(engine);
                }
            }
            if engine_filter.is_empty() {
                return Err("Choose Claude Code or Codex to scan.".into());
            }
        }
        _ => {
            engine_filter.insert(CliSessionEngine::Claude);
            engine_filter.insert(CliSessionEngine::Codex);
            engine_filter.insert(CliSessionEngine::Gemini);
            engine_filter.insert(CliSessionEngine::OpenCode);
            engine_filter.insert(CliSessionEngine::Cursor);
            engine_filter.insert(CliSessionEngine::Cline);
        }
    }
    let limit = limit.unwrap_or(MAX_DISCOVER_RESULTS);
    crate::files::blocking(move || {
        discover_sessions_blocking(&store, &account, &protected, &engine_filter, limit)
    })
    .await
}

/// Imports selected local Claude Code and Codex JSONL transcripts into Misty's local SQLite store
/// (`conversations`, `conversation_turns`, and `engine_sessions`) with secret redaction.
#[tauri::command]
pub async fn agent_sessions_import(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    request: ImportSessionsRequest,
) -> Result<ImportSessionsResponse, String> {
    let account = resolve_window_account(&webview, request.account)?;
    if request.items.is_empty() {
        return Ok(ImportSessionsResponse {
            results: Vec::new(),
            imported_count: 0,
            skipped_count: 0,
            failed_count: 0,
        });
    }
    if request.items.len() > MAX_IMPORT_ITEMS {
        return Err(format!(
            "Import up to {MAX_IMPORT_ITEMS} sessions at a time."
        ));
    }
    let import_id = request.import_id;
    if let Some(id) = &import_id {
        record::check_id(id)?;
    }
    let store = state.environment.store();
    let protected = vec![state.environment.misty_dir()];
    let items = request.items;
    crate::files::blocking(move || {
        let roots = cli_session_roots();
        let home = dirs::home_dir();
        let mut existing = load_existing_imports(&store, &account)?;
        let mut results = Vec::with_capacity(items.len());
        let mut imported_count = 0usize;
        let mut skipped_count = 0usize;
        let mut failed_count = 0usize;

        for item in &items {
            let outcome = import_one_item(
                &store,
                &account,
                &roots,
                &protected,
                home.as_deref(),
                &mut existing,
                item,
            );
            if outcome.ok {
                if outcome.already_existed {
                    skipped_count += 1;
                } else {
                    imported_count += 1;
                    if let (Some(import), Some(chat)) = (&import_id, &outcome.conversation_id) {
                        record::add_chat(
                            &store,
                            &account,
                            import,
                            chat,
                            &outcome.title,
                            outcome.turn_count,
                        )?;
                    }
                }
            } else {
                failed_count += 1;
            }
            results.push(outcome);
        }

        Ok(ImportSessionsResponse {
            results,
            imported_count,
            skipped_count,
            failed_count,
        })
    })
    .await
}
