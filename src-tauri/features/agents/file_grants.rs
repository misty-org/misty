// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Folders the person lends an agent. A grant names one agent, one folder, whether it may change
//! things there or only read, and how long it lasts: a task grant from 5 minutes to 12 hours (an
//! hour unless the person says otherwise), a standing grant up to 30 days. The person ends one at
//! any moment, and extending sets a new end measured from now, within the same bounds. While an
//! agent holds any grant it reaches only its granted folders and its own chat folder, whatever
//! Files may open; with none it keeps the whole-disk reach the person gave Files. Grants live in
//! `misty.db` on this computer and never sync.
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::files::db;

const MINUTE: i64 = 60 * 1000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantKind {
    Task,
    Standing,
}

impl GrantKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Standing => "standing",
        }
    }

    fn parse(text: &str) -> Self {
        if text == "standing" {
            Self::Standing
        } else {
            Self::Task
        }
    }

    fn bounds(self) -> (i64, i64, i64) {
        match self {
            Self::Task => (5 * MINUTE, 12 * HOUR, HOUR),
            Self::Standing => (5 * MINUTE, 30 * DAY, 30 * DAY),
        }
    }

    fn lifetime(self, asked_minutes: Option<i64>) -> i64 {
        let (least, most, default) = self.bounds();
        asked_minutes
            .map(|minutes| minutes.saturating_mul(MINUTE))
            .unwrap_or(default)
            .clamp(least, most)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub id: String,
    pub agent_id: String,
    pub root: PathBuf,
    pub caps: Caps,
    pub kind: GrantKind,
    pub label: String,
    pub created_at: i64,
    pub expires_at: i64,
    pub revoked_at: Option<i64>,
}

impl Grant {
    pub fn live(&self, now: i64) -> bool {
        self.revoked_at.is_none() && self.expires_at > now
    }

    pub fn holds(&self, path: &Path) -> bool {
        crate::files::agent_authorize::inside(path, &self.root)
    }
}

fn row(row: &Row<'_>) -> rusqlite::Result<Grant> {
    let caps: String = row.get("caps")?;
    let kind: String = row.get("kind")?;
    let root: String = row.get("root")?;
    Ok(Grant {
        id: row.get("id")?,
        agent_id: row.get("agent_id")?,
        root: PathBuf::from(root),
        caps: Caps::parse(&caps),
        kind: GrantKind::parse(&kind),
        label: row.get("label")?,
        created_at: row.get("created_at")?,
        expires_at: row.get("expires_at")?,
        revoked_at: row.get("revoked_at")?,
    })
}

fn sql(error: rusqlite::Error) -> String {
    format!("Misty couldn't keep its folder grants: {error}")
}

fn folder_root(agent_id: &str, folder: &Path) -> Result<PathBuf, String> {
    if agent_id.trim().is_empty() {
        return Err("Pick an agent to lend this folder to.".into());
    }
    let root = crate::agents::canonical(folder)
        .map_err(|_| "That folder isn't there any more.".to_owned())?;
    if !file_access::fs::is_dir(&root) {
        return Err("Only a folder can be lent to an agent.".into());
    }
    Ok(root)
}

fn fresh(
    agent_id: &str,
    root: PathBuf,
    caps: Caps,
    kind: GrantKind,
    minutes: Option<i64>,
    label: &str,
    now: i64,
) -> Grant {
    Grant {
        id: uuid::Uuid::new_v4().to_string(),
        agent_id: agent_id.to_owned(),
        root,
        caps,
        kind,
        label: label.trim().to_owned(),
        created_at: now,
        expires_at: now + kind.lifetime(minutes),
        revoked_at: None,
    }
}

pub(crate) fn create(
    app: &tauri::AppHandle,
    agent_id: &str,
    folder: &Path,
    caps: Caps,
    kind: GrantKind,
    minutes: Option<i64>,
    label: &str,
) -> Result<Grant, String> {
    let root = folder_root(agent_id, folder)?;
    crate::files::agent_paths::admit_path(&root, file_access::Access::Read)?;
    let grant = fresh(agent_id, root, caps, kind, minutes, label, db::now_ms());
    insert(app, &grant)?;
    crate::sources_app::ensure_contents_folder(&grant.root);
    Ok(grant)
}

fn insert(app: &tauri::AppHandle, grant: &Grant) -> Result<(), String> {
    db::with(app, |connection| insert_on(connection, grant))
}

fn insert_on(connection: &Connection, grant: &Grant) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO agent_file_grants
             (id, agent_id, root, caps, kind, label, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                grant.id,
                grant.agent_id,
                grant.root.to_string_lossy(),
                grant.caps.as_str(),
                grant.kind.as_str(),
                grant.label,
                grant.created_at,
                grant.expires_at
            ],
        )
        .map_err(sql)?;
    Ok(())
}

fn remote_grant(
    agent_id: &str,
    uri: &str,
    caps: Caps,
    kind: GrantKind,
    minutes: Option<i64>,
    label: &str,
    now: i64,
) -> Result<Grant, String> {
    if agent_id.trim().is_empty() {
        return Err("Pick an agent to lend this place to.".into());
    }
    let uri = uri.trim().trim_end_matches('/');
    if uri.split('/').any(|part| part == "..") {
        return Err("That address can't be lent.".into());
    }
    Ok(fresh(
        agent_id,
        PathBuf::from(uri),
        caps,
        kind,
        minutes,
        label,
        now,
    ))
}

pub(crate) fn create_remote(
    app: &tauri::AppHandle,
    agent_id: &str,
    uri: &str,
    caps: Caps,
    kind: GrantKind,
    minutes: Option<i64>,
    label: &str,
) -> Result<Grant, String> {
    let grant = remote_grant(agent_id, uri, caps, kind, minutes, label, db::now_ms())?;
    insert(app, &grant)?;
    Ok(grant)
}

pub(crate) fn get(app: &tauri::AppHandle, id: &str) -> Result<Option<Grant>, String> {
    db::with(app, |connection| get_on(connection, id))
}

fn get_on(connection: &Connection, id: &str) -> Result<Option<Grant>, String> {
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
    let now = db::now_ms();
    db::with(app, |connection| {
        listed_on(connection, agent_id, include_ended, now)
    })
}

fn listed_on(
    connection: &Connection,
    agent_id: Option<&str>,
    include_ended: bool,
    now: i64,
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
        .filter(|grant| include_ended || grant.live(now))
        .collect())
}

pub(crate) fn live_for(app: &tauri::AppHandle, agent_id: &str) -> Result<Vec<Grant>, String> {
    listed(app, Some(agent_id), false)
}

pub(crate) fn revoke(app: &tauri::AppHandle, id: &str) -> Result<(), String> {
    let now = db::now_ms();
    db::with(app, |connection| revoke_on(connection, id, now))
}

fn revoke_on(connection: &Connection, id: &str, now: i64) -> Result<(), String> {
    connection
        .execute(
            "UPDATE agent_file_grants SET revoked_at = ?2 WHERE id = ?1 AND revoked_at IS NULL",
            params![id, now],
        )
        .map_err(sql)?;
    Ok(())
}

pub(crate) fn extend(
    app: &tauri::AppHandle,
    id: &str,
    minutes: Option<i64>,
) -> Result<Grant, String> {
    let grant = get(app, id)?.ok_or("That grant isn't there any more.")?;
    let now = db::now_ms();
    let expires_at = extended(&grant, minutes, now)?;
    db::with(app, |connection| set_end(connection, id, expires_at))?;
    Ok(Grant {
        expires_at,
        ..grant
    })
}

fn extended(grant: &Grant, minutes: Option<i64>, now: i64) -> Result<i64, String> {
    if !grant.live(now) {
        return Err("That grant has ended; lend the folder again.".into());
    }
    Ok(now + grant.kind.lifetime(minutes))
}

fn set_end(connection: &Connection, id: &str, expires_at: i64) -> Result<(), String> {
    connection
        .execute(
            "UPDATE agent_file_grants SET expires_at = ?2 WHERE id = ?1",
            params![id, expires_at],
        )
        .map_err(sql)?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LendRequest {
    agent_id: String,
    path: String,
    #[serde(default)]
    writes: bool,
    #[serde(default)]
    standing: bool,
    minutes: Option<i64>,
    #[serde(default)]
    label: String,
}

impl LendRequest {
    fn caps(&self) -> Caps {
        if self.writes {
            Caps::ReadWrite
        } else {
            Caps::Read
        }
    }

    fn kind(&self) -> GrantKind {
        if self.standing {
            GrantKind::Standing
        } else {
            GrantKind::Task
        }
    }
}

#[tauri::command]
pub async fn agent_file_grant_create(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    request: LendRequest,
) -> Result<Grant, String> {
    crate::project::person_window(&webview)?;
    if crate::sources_app::remote::is_remote(&request.path) {
        return crate::files::blocking(move || {
            create_remote(
                &app,
                &request.agent_id,
                &request.path,
                request.caps(),
                request.kind(),
                request.minutes,
                &request.label,
            )
        })
        .await;
    }
    let folder = crate::files::asked_path(&request.path)?;
    crate::files::blocking(move || {
        create(
            &app,
            &request.agent_id,
            &folder,
            request.caps(),
            request.kind(),
            request.minutes,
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

#[tauri::command]
pub async fn agent_file_grant_extend(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    id: String,
    minutes: Option<i64>,
) -> Result<Grant, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || extend(&app, &id, minutes)).await
}

#[cfg(test)]
#[path = "file_grants_tests.rs"]
mod lending_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifetimes_stay_inside_their_kind() {
        assert_eq!(GrantKind::Task.lifetime(None), HOUR);
        assert_eq!(GrantKind::Task.lifetime(Some(1)), 5 * MINUTE);
        assert_eq!(GrantKind::Task.lifetime(Some(24 * 60)), 12 * HOUR);
        assert_eq!(GrantKind::Standing.lifetime(None), 30 * DAY);
        assert_eq!(GrantKind::Standing.lifetime(Some(90 * 24 * 60)), 30 * DAY);
    }
}
