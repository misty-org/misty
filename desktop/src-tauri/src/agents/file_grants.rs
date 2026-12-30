//! Folders the person gives an agent access to. A grant names one agent, one folder, and whether
//! it may change things there or only read. It is given once and kept until the person removes it;
//! nothing about it runs out. Outside those folders and its own chat folder an agent has to ask
//! (`files/agent_ask.rs`), and a no is kept in `files/agent_access.rs`. The person's own windows
//! may open such a folder too, so its versions and an agent's changes there can be looked over. A
//! removed grant stays as a row marked removed, so the changes an agent made there while it had
//! access still show. Grants live in `misty.db` on this computer and never sync.
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};

use crate::files::db;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Caps {
    Read,
    ReadWrite,
}

impl Caps {
    fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::ReadWrite => "read_write",
        }
    }

    fn parse(text: &str) -> Self {
        if text == "read_write" {
            Self::ReadWrite
        } else {
            Self::Read
        }
    }

    pub fn writes(self) -> bool {
        self == Self::ReadWrite
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub id: String,
    pub agent_id: String,
    pub root: PathBuf,
    pub caps: Caps,
    pub label: String,
    pub created_at: i64,
    pub revoked_at: Option<i64>,
}

impl Grant {
    pub fn live(&self) -> bool {
        self.revoked_at.is_none()
    }

    pub fn holds(&self, path: &Path) -> bool {
        crate::files::agent_authorize::inside(path, &self.root)
    }
}

fn row(row: &Row<'_>) -> rusqlite::Result<Grant> {
    let caps: String = row.get("caps")?;
    let root: String = row.get("root")?;
    Ok(Grant {
        id: row.get("id")?,
        agent_id: row.get("agent_id")?,
        root: PathBuf::from(root),
        caps: Caps::parse(&caps),
        label: row.get("label")?,
        created_at: row.get("created_at")?,
        revoked_at: row.get("revoked_at")?,
    })
}

fn sql(error: rusqlite::Error) -> String {
    format!("Misty couldn't keep its folder grants: {error}")
}

fn folder_root(agent_id: &str, folder: &Path) -> Result<PathBuf, String> {
    if agent_id.trim().is_empty() {
        return Err("Pick an agent to give this folder to.".into());
    }
    let root = crate::agents::canonical(folder)
        .map_err(|_| "That folder isn't there any more.".to_owned())?;
    if !misty_core::files::fs::is_dir(&root) {
        return Err("Only a folder can be given to an agent.".into());
    }
    let home = dirs::home_dir().and_then(|home| crate::agents::canonical(home).ok());
    not_everything(&root, home.as_deref())?;
    Ok(root)
}

/// No agent is given a whole disk or the home folder, whoever would give it.
fn not_everything(root: &Path, home: Option<&Path>) -> Result<(), String> {
    if crate::files::is_whole_drive(root) {
        return Err("Pick a folder, not a whole disk.".into());
    }
    if home.is_some_and(|home| home.starts_with(root)) {
        return Err("Pick a folder inside your home folder, not the home folder itself.".into());
    }
    Ok(())
}

fn fresh(agent_id: &str, root: PathBuf, caps: Caps, label: &str, now: i64) -> Grant {
    Grant {
        id: uuid::Uuid::new_v4().to_string(),
        agent_id: agent_id.to_owned(),
        root,
        caps,
        label: label.trim().to_owned(),
        created_at: now,
        revoked_at: None,
    }
}

pub(crate) fn create(
    app: &tauri::AppHandle,
    agent_id: &str,
    folder: &Path,
    caps: Caps,
    label: &str,
) -> Result<Grant, String> {
    let root = folder_root(agent_id, folder)?;
    crate::files::agent_paths::admit_path(&root, misty_core::files::Access::Read)?;
    let access = if caps.writes() {
        misty_core::files::Access::Write
    } else {
        misty_core::files::Access::Read
    };
    let (kept, lowered) = db::with(app, |connection| {
        let lowered = !caps.writes()
            && live_on(connection, agent_id)?
                .iter()
                .any(|held| held.root == root && held.caps.writes());
        // What the person gives takes back the no they gave before. This may also lower a grant to
        // reading, which an answer to an agent's question never does.
        keep(connection, agent_id, &root, caps, label)?;
        let kept = crate::files::agent_access::allow(connection, agent_id, &root, access)?;
        Ok((kept, lowered))
    })?;
    if lowered {
        taken_back(agent_id, &root);
    }
    misty_core::files::allow_shared_folder(&kept.root, misty_core::files::Access::Write);
    Ok(kept)
}

pub(crate) fn keep(
    connection: &Connection,
    agent_id: &str,
    root: &Path,
    caps: Caps,
    label: &str,
) -> Result<Grant, String> {
    keep_on(
        connection,
        fresh(agent_id, root.to_path_buf(), caps, label, db::now_ms()),
    )
}

fn keep_on(connection: &Connection, grant: Grant) -> Result<Grant, String> {
    let held = listed_on(connection, Some(&grant.agent_id), false)?
        .into_iter()
        .find(|held| held.root == grant.root);
    let Some(held) = held else {
        insert_on(connection, &grant)?;
        return Ok(grant);
    };
    connection
        .execute(
            "UPDATE agent_file_grants SET caps = ?2 WHERE id = ?1",
            params![held.id, grant.caps.as_str()],
        )
        .map_err(sql)?;
    Ok(Grant {
        caps: grant.caps,
        ..held
    })
}

fn insert_on(connection: &Connection, grant: &Grant) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO agent_file_grants
             (id, agent_id, root, caps, label, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                grant.id,
                grant.agent_id,
                grant.root.to_string_lossy(),
                grant.caps.as_str(),
                grant.label,
                grant.created_at
            ],
        )
        .map_err(sql)?;
    Ok(())
}

#[cfg(test)]
fn get_on(connection: &Connection, id: &str) -> Result<Option<Grant>, String> {
    use rusqlite::OptionalExtension;
    connection
        .query_row(
            "SELECT * FROM agent_file_grants WHERE id = ?1",
            params![id],
            row,
        )
        .optional()
        .map_err(sql)
}

pub(crate) fn listed(
    app: &tauri::AppHandle,
    agent_id: Option<&str>,
    include_ended: bool,
) -> Result<Vec<Grant>, String> {
    db::with(app, |connection| {
        listed_on(connection, agent_id, include_ended)
    })
}

pub(crate) fn live_on(connection: &Connection, agent_id: &str) -> Result<Vec<Grant>, String> {
    listed_on(connection, Some(agent_id), false)
}

pub(crate) fn listed_on(
    connection: &Connection,
    agent_id: Option<&str>,
    include_ended: bool,
) -> Result<Vec<Grant>, String> {
    let all = {
        let mut statement = connection
            .prepare(
                "SELECT * FROM agent_file_grants
                 WHERE (?1 IS NULL OR agent_id = ?1)
                 ORDER BY created_at DESC",
            )
            .map_err(sql)?;
        let rows = statement.query_map(params![agent_id], row).map_err(sql)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(sql)?
    };
    Ok(all
        .into_iter()
        .filter(|grant| include_ended || grant.live())
        .collect())
}

pub(crate) fn open_granted_folders(app: &tauri::AppHandle) {
    for grant in listed(app, None, false).unwrap_or_default() {
        misty_core::files::allow_shared_folder(&grant.root, misty_core::files::Access::Write);
    }
}

pub(crate) fn live_for(app: &tauri::AppHandle, agent_id: &str) -> Result<Vec<Grant>, String> {
    listed(app, Some(agent_id), false)
}

pub(crate) fn live_in(
    store: &misty_core::storage::store::Store,
    agent_id: &str,
) -> Result<Vec<Grant>, String> {
    let connection = store.connect().map_err(sql)?;
    listed_on(&connection, Some(agent_id), false)
}

pub(crate) fn revoke(app: &tauri::AppHandle, id: &str) -> Result<(), String> {
    let now = db::now_ms();
    let taken = db::with(app, |connection| {
        revoke_on(connection, id, now)?;
        Ok(listed_on(connection, None, true)?
            .into_iter()
            .find(|grant| grant.id == id))
    })?;
    if let Some(grant) = taken {
        taken_back(&grant.agent_id, &grant.root);
    }
    Ok(())
}

/// Ends the runs of an agent whose folder the person just took back, since an engine keeps the
/// folders it was opened with. The answer has to be kept first.
pub(crate) fn taken_back(agent: &str, root: &Path) {
    crate::files::agent_reach::forget_once(agent, root);
    crate::engines::runs::stop_agent(agent);
}

pub(crate) fn revoke_on(connection: &Connection, id: &str, now: i64) -> Result<(), String> {
    connection
        .execute(
            "UPDATE agent_file_grants SET revoked_at = ?2 WHERE id = ?1 AND revoked_at IS NULL",
            params![id, now],
        )
        .map_err(sql)?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrantRequest {
    agent_id: String,
    path: String,
    #[serde(default = "writes_by_default")]
    writes: bool,
    #[serde(default)]
    label: String,
}

fn writes_by_default() -> bool {
    true
}

impl GrantRequest {
    fn caps(&self) -> Caps {
        if self.writes {
            Caps::ReadWrite
        } else {
            Caps::Read
        }
    }
}

#[tauri::command]
pub async fn agent_file_grant_create(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    request: GrantRequest,
) -> Result<Grant, String> {
    crate::project::person_window(&webview)?;
    let folder = crate::files::asked_path(&request.path)?;
    crate::files::blocking(move || {
        create(
            &app,
            &request.agent_id,
            &folder,
            request.caps(),
            &request.label,
        )
    })
    .await
}

#[tauri::command]
pub async fn agent_file_grants_list(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    agent_id: Option<String>,
) -> Result<Vec<Grant>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || listed(&app, agent_id.as_deref(), false)).await
}

#[tauri::command]
pub async fn agent_file_grant_revoke(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    id: String,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || revoke(&app, &id)).await
}

#[cfg(test)]
#[path = "file_grants_tests.rs"]
mod grant_tests;
