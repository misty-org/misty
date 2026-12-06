// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! The one check every agent's file tool passes, for every path it names, after the disk gate's
//! own: the path is spelled without `..`; it resolves, through every link, to where the agent is
//! allowed (inside a folder lent to it with the access it needs, or its own chat folder, once it
//! holds any grant); a write never touches the files that tell agents how to work (`AGENTS.md`,
//! `CLAUDE.md`, `SKILL.md`, `GEMINI.md`, `.cursor/rules`, `.github/workflows`, alongside the
//! secrets and `.git` the disk gate already closes), however the name is spelled; and the decision,
//! allowed or not, is written to `agent_file_audit` before the tool answers. A tool call runs on one
//! blocking thread, so the caller travels with it there (`within`), and every `admit` on that
//! thread is checked against it.
use std::{
    cell::RefCell,
    ffi::OsStr,
    path::{Component, Path, PathBuf},
};

use file_access::Access;
use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::db;
use crate::agents::file_grants;

#[derive(Clone)]
pub(crate) struct AgentCaller {
    pub(crate) app: AppHandle,
    pub(crate) account: String,
    pub(crate) agent: String,
    pub(crate) chat: String,
    pub(crate) run: String,
    pub(crate) op: String,
}

thread_local! {
    static CALLER: RefCell<Option<AgentCaller>> = const { RefCell::new(None) };
}

struct Clear;

impl Drop for Clear {
    fn drop(&mut self) {
        CALLER.with(|caller| caller.borrow_mut().take());
    }
}

pub(crate) fn within<T>(caller: AgentCaller, work: impl FnOnce() -> T) -> T {
    CALLER.with(|slot| *slot.borrow_mut() = Some(caller));
    let _clear = Clear;
    work()
}

pub(crate) fn caller() -> Option<AgentCaller> {
    CALLER.with(|slot| slot.borrow().clone())
}

const AGENT_FILES: &[&str] = &[
    "agents.md",
    "agent.md",
    "claude.md",
    "skill.md",
    "gemini.md",
    "agents~1.md",
    "claude~1.md",
    "git~1",
];

const AGENT_FOLDERS: &[(&str, &str)] = &[(".cursor", "rules"), (".github", "workflows")];

fn ignorable(c: char) -> bool {
    matches!(c,
        '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}')
}

pub(crate) fn fold(name: &OsStr) -> String {
    let text = name.to_string_lossy();
    let text = text.split(':').next().unwrap_or("");
    let kept: String = text.chars().filter(|c| !ignorable(*c)).collect();
    kept.trim_end_matches(['.', ' ']).to_lowercase()
}

pub(crate) fn protected(path: &Path) -> Option<String> {
    let parts: Vec<String> = path
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(fold(name)),
            _ => None,
        })
        .collect();
    for (index, part) in parts.iter().enumerate() {
        if AGENT_FILES.contains(&part.as_str()) {
            return Some(part.clone());
        }
        if let Some(next) = parts.get(index + 1) {
            if AGENT_FOLDERS
                .iter()
                .any(|(folder, inner)| part == folder && next == inner)
            {
                return Some(format!("{part}/{next}"));
            }
        }
    }
    None
}

fn same_name(a: &OsStr, b: &OsStr) -> bool {
    if cfg!(any(target_os = "macos", windows)) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

pub(crate) fn inside(path: &Path, root: &Path) -> bool {
    let mut path = path.components();
    for part in root.components() {
        match path.next() {
            Some(next) if same_name(next.as_os_str(), part.as_os_str()) => {}
            _ => return false,
        }
    }
    true
}

pub(crate) fn resolve(path: &Path) -> Result<PathBuf, String> {
    if path
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return Err("Agents name paths without \"..\".".into());
    }
    let mut existing = path.to_path_buf();
    let mut rest = Vec::new();
    loop {
        if let Ok(meta) = file_access::disk::fs_disk::symlink_metadata(&existing) {
            if meta.file_type().is_symlink()
                && file_access::disk::fs_disk::metadata(&existing).is_err()
            {
                return Err("That path goes through a link that points nowhere.".into());
            }
            let real = crate::agents::canonical(&existing).map_err(|error| error.to_string())?;
            let mut resolved = real;
            for part in rest.iter().rev() {
                resolved.push(part);
            }
            return Ok(resolved);
        }
        let Some(name) = existing.file_name().map(OsStr::to_owned) else {
            return Ok(path.to_path_buf());
        };
        rest.push(name);
        if !existing.pop() {
            return Ok(path.to_path_buf());
        }
    }
}

fn chat_folder(caller: &AgentCaller) -> Option<PathBuf> {
    let runtime = caller
        .app
        .try_state::<crate::app::runtime::MistyRuntime>()?;
    let store = runtime.environment.store();
    let folder = if caller.chat.is_empty() {
        crate::engines::chat_folder::run_branch_folder(&store, &caller.account, &caller.agent, &caller.run)
    } else {
        crate::engines::chat_folder::current(&store, &caller.account, &caller.chat)
    };
    folder.and_then(|folder| crate::agents::canonical(folder).ok())
}

pub(crate) struct Decision {
    pub(crate) grant: Option<String>,
}

pub(crate) fn decide(
    caller: &AgentCaller,
    path: &Path,
    access: Access,
) -> Result<Decision, String> {
    let resolved = resolve(path)?;
    if access == Access::Write {
        if let Some(name) = protected(path).or_else(|| protected(&resolved)) {
            return Err(format!(
                "Agents don't change {name}: it tells agents how to work, so it stays the person's. Nothing was done."
            ));
        }
    }
    let grants = file_grants::live_for(&caller.app, &caller.agent)?;
    if grants.is_empty() {
        return Ok(Decision { grant: None });
    }
    if chat_folder(caller).is_some_and(|folder| inside(&resolved, &folder)) {
        return Ok(Decision { grant: None });
    }
    let fitting = grants
        .iter()
        .filter(|grant| grant.holds(&resolved))
        .find(|grant| access == Access::Read || grant.caps.writes());
    match fitting {
        Some(grant) => Ok(Decision {
            grant: Some(grant.id.clone()),
        }),
        None if grants.iter().any(|grant| grant.holds(&resolved)) => Err(
            "That folder is lent to you to read, not to change. Nothing was done.".into(),
        ),
        None => Err(
            "That folder isn't lent to you. The person lends a folder from Files with Lend to agent. Nothing was done."
                .into(),
        ),
    }
}

pub(crate) fn authorize(path: &Path, access: Access) -> Result<(), String> {
    let Some(caller) = caller() else {
        return Ok(());
    };
    let decided = decide(&caller, path, access);
    let (grant, result, reason) = match &decided {
        Ok(decision) => (decision.grant.clone(), "ok", None),
        Err(reason) => (None, "denied", Some(reason.clone())),
    };
    record(
        &caller,
        &Entry {
            grant: grant.as_deref(),
            op: &caller.op,
            path,
            result,
            reason: reason.as_deref(),
            content_hash: None,
            replaced: None,
            bytes: None,
        },
    )?;
    decided.map(drop)
}

pub(crate) struct Entry<'a> {
    pub(crate) grant: Option<&'a str>,
    pub(crate) op: &'a str,
    pub(crate) path: &'a Path,
    pub(crate) result: &'a str,
    pub(crate) reason: Option<&'a str>,
    pub(crate) content_hash: Option<&'a str>,
    pub(crate) replaced: Option<&'a str>,
    pub(crate) bytes: Option<u64>,
}

pub(crate) fn record(caller: &AgentCaller, entry: &Entry<'_>) -> Result<(), String> {
    db::with(&caller.app, |connection| {
        connection
            .execute(
                "INSERT INTO agent_file_audit
                 (at, agent_id, chat_id, grant_id, op, path, result, reason, content_hash, replaced, bytes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    db::now_ms(),
                    caller.agent,
                    caller.chat,
                    entry.grant,
                    entry.op,
                    entry.path.to_string_lossy(),
                    entry.result,
                    entry.reason,
                    entry.content_hash,
                    entry.replaced,
                    entry.bytes.map(|bytes| bytes as i64),
                ],
            )
            .map_err(|error| format!("Misty couldn't note what the agent did: {error}"))?;
        connection
            .execute(
                "DELETE FROM agent_file_audit WHERE at < ?1",
                params![db::now_ms() - 30 * 24 * 60 * 60 * 1000],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    })
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditRow {
    pub id: i64,
    pub at: i64,
    pub agent_id: String,
    pub chat_id: String,
    pub op: String,
    pub path: String,
    pub result: String,
    pub reason: Option<String>,
    pub content_hash: Option<String>,
    pub replaced: Option<String>,
    pub bytes: Option<i64>,
}

pub(crate) fn history(
    app: &AppHandle,
    path: Option<&str>,
    agent: Option<&str>,
    changes_only: bool,
    limit: usize,
) -> Result<Vec<AuditRow>, String> {
    db::with(app, |connection| {
        let mut statement = connection
            .prepare(
                "SELECT id, at, agent_id, chat_id, op, path, result, reason, content_hash, replaced, bytes
                 FROM agent_file_audit
                 WHERE (?1 IS NULL OR path = ?1)
                   AND (?2 IS NULL OR agent_id = ?2)
                   AND (?3 = 0 OR (result = 'ok' AND content_hash IS NOT NULL))
                 ORDER BY at DESC, id DESC
                 LIMIT ?4",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(
                params![path, agent, changes_only as i64, limit as i64],
                |row| {
                    Ok(AuditRow {
                        id: row.get(0)?,
                        at: row.get(1)?,
                        agent_id: row.get(2)?,
                        chat_id: row.get(3)?,
                        op: row.get(4)?,
                        path: row.get(5)?,
                        result: row.get(6)?,
                        reason: row.get(7)?,
                        content_hash: row.get(8)?,
                        replaced: row.get(9)?,
                        bytes: row.get(10)?,
                    })
                },
            )
            .map_err(|error| error.to_string())?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|error| error.to_string())
    })
}

#[tauri::command]
pub async fn files_agent_changes(
    app: AppHandle,
    webview: tauri::Webview,
    path: String,
) -> Result<Vec<AuditRow>, String> {
    super::person_window(&webview)?;
    super::blocking(move || history(&app, Some(&path), None, true, 20)).await
}

fn undo_change(app: &AppHandle, path: &Path, replaced: &str) -> Result<Vec<String>, String> {
    let known = history(app, Some(&path.to_string_lossy()), None, true, 200)?
        .into_iter()
        .any(|row| row.replaced.as_deref() == Some(replaced));
    if !known {
        return Err("That change isn't one an agent made here.".into());
    }
    super::trash::attach(app);
    if file_access::disk::fs_disk::symlink_metadata(path).is_ok() {
        let (_, failures) = super::trash::trash_paths(&[path.to_path_buf()]);
        if let Some(failure) = failures.into_iter().next() {
            return Err(failure.error);
        }
    }
    let (result, _) = super::trash::put_back_ids(&[replaced.to_owned()]);
    match result.failed.first() {
        Some(failure) => Err(failure.error.clone()),
        None => Ok(result.created),
    }
}

#[tauri::command]
pub async fn files_agent_change_undo(
    app: AppHandle,
    webview: tauri::Webview,
    path: String,
    replaced: String,
) -> Result<Vec<String>, String> {
    super::person_window(&webview)?;
    let path = super::asked_path(&path)?;
    super::blocking(move || undo_change(&app, &path, &replaced)).await
}

#[cfg(all(test, unix))]
#[path = "agent_authorize_tests.rs"]
mod path_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_instructions_are_protected_however_spelled() {
        for path in [
            "/p/AGENTS.md",
            "/p/sub/claude.MD",
            "/p/Skill.md.",
            "/p/CLAUDE~1.MD",
            "/p/.github/workflows/ci.yml",
            "/p/.Cursor/Rules/a.mdc",
            "/p/agents.md:stream",
            "/p/AGENTS\u{200b}.md",
        ] {
            assert!(protected(Path::new(path)).is_some(), "{path}");
        }
        for path in ["/p/readme.md", "/p/.github/issue.md", "/p/agents/notes.md"] {
            assert!(protected(Path::new(path)).is_none(), "{path}");
        }
    }

    #[test]
    fn inside_compares_whole_names() {
        assert!(inside(Path::new("/a/b/c"), Path::new("/a/b")));
        assert!(inside(Path::new("/a/b"), Path::new("/a/b")));
        assert!(!inside(Path::new("/a/bc"), Path::new("/a/b")));
        assert!(!inside(Path::new("/a"), Path::new("/a/b")));
    }

    #[test]
    fn parent_steps_are_refused() {
        assert!(resolve(Path::new("/a/../b")).is_err());
    }
}
