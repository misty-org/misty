//! The folders the person closed to an agent, kept beside the ones they gave it
//! (`agents/file_grants.rs`), and the one list of both that Settings shows. A no to reading closes
//! the folder and what is in it; a no to changing leaves reading as it was. A no follows its folder
//! when the folder is moved or renamed. Between a yes and a no the one nearer to the item counts,
//! and a folder never has a yes and a no for the same thing: giving either takes the other away.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use misty_core::files::{
    disk::{settle, WalkFor},
    Access,
};
use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Webview};

use super::{agent_reach, db};
use crate::agents::file_grants::{self, Caps, Grant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) agent_id: String,
    pub(crate) root: PathBuf,
    /// `Read` closes the folder. `Write` closes it only to changes.
    pub(crate) access: Access,
    pub(crate) identity: Option<String>,
    pub(crate) created_at: i64,
}

impl Refusal {
    pub(crate) fn closes(&self, access: Access) -> bool {
        self.access == Access::Read || access == Access::Write
    }
}

fn access_text(access: Access) -> &'static str {
    match access {
        Access::Read => "read",
        Access::Write => "change",
    }
}

fn sql(error: rusqlite::Error) -> String {
    format!("Misty couldn't keep what this agent may open: {error}")
}

/// What stays the same about a folder when it is renamed or moved. None when it isn't there.
pub(crate) fn identity_of(folder: &Path) -> Option<String> {
    misty_core::files::disk::without_agent_shut(|| settle::identity(folder, WalkFor::Agent))
        .ok()
        .flatten()
}

/// Where a closed folder went, when something else or nothing is at its place now.
pub(crate) fn moved_to(refusal: &Refusal) -> Option<PathBuf> {
    let identity = refusal.identity.as_deref()?;
    if identity_of(&refusal.root).as_deref() == Some(identity) {
        return None;
    }
    misty_core::files::disk::without_agent_shut(|| {
        settle::moved_from(&refusal.root, identity, WalkFor::Agent)
    })
}

fn row(row: &Row<'_>) -> rusqlite::Result<Refusal> {
    let (root, access): (String, String) = (row.get("root")?, row.get("access")?);
    Ok(Refusal {
        agent_id: row.get("agent_id")?,
        root: PathBuf::from(root),
        access: if access == "change" {
            Access::Write
        } else {
            Access::Read
        },
        identity: row.get("identity")?,
        created_at: row.get("created_at")?,
    })
}

/// Rows that name another computer are from before files tools kept to this one, and count for
/// nothing.
fn all_refusals(connection: &Connection, agent: Option<&str>) -> Result<Vec<Refusal>, String> {
    connection
        .prepare(
            "SELECT * FROM agent_file_refusals
             WHERE computer = '' AND (?1 IS NULL OR agent_id = ?1)",
        )
        .and_then(|mut statement| statement.query_map(params![agent], row)?.collect())
        .map_err(sql)
}

/// The folders that are closed to an agent.
pub(crate) fn refusals(connection: &Connection, agent: &str) -> Result<Vec<Refusal>, String> {
    all_refusals(connection, Some(agent))
}

/// Takes away the noes at one folder: all of them, or only those that stand in the way of `access`.
fn clear(
    connection: &Connection,
    agent: &str,
    root: &Path,
    access: Option<Access>,
) -> Result<(), String> {
    let identity = identity_of(root).unwrap_or_default();
    connection
        .execute(
            "DELETE FROM agent_file_refusals
             WHERE agent_id = ?1 AND computer = ''
               AND (root = ?2 OR (?3 != '' AND identity = ?3))
               AND (?4 = 0 OR access = 'read')",
            params![
                agent,
                root.to_string_lossy(),
                identity,
                (access == Some(Access::Read)) as i64,
            ],
        )
        .map_err(sql)?;
    Ok(())
}

/// Keeps a yes. One for reading never takes away a yes for changing that is there already.
pub(crate) fn allow(
    connection: &Connection,
    agent: &str,
    root: &Path,
    access: Access,
) -> Result<Grant, String> {
    let work = connection.unchecked_transaction().map_err(sql)?;
    let changes = access == Access::Write
        || file_grants::live_on(&work, agent)?
            .iter()
            .any(|grant| grant.root == root && grant.caps.writes());
    let caps = if changes { Caps::ReadWrite } else { Caps::Read };
    let kept = file_grants::keep(&work, agent, root, caps, "")?;
    clear(&work, agent, root, Some(access))?;
    work.commit().map_err(sql)?;
    Ok(kept)
}

/// Keeps a no, and takes away what the folder's own yes had given of the same thing.
pub(crate) fn refuse(
    connection: &Connection,
    agent: &str,
    root: &Path,
    access: Access,
) -> Result<(), String> {
    let work = connection.unchecked_transaction().map_err(sql)?;
    if access == Access::Read {
        clear(&work, agent, root, None)?;
    }
    work.execute(
        "INSERT OR REPLACE INTO agent_file_refusals
         (agent_id, computer, computer_name, root, access, identity, created_at)
         VALUES (?1, '', '', ?2, ?3, ?4, ?5)",
        params![
            agent,
            root.to_string_lossy(),
            access_text(access),
            identity_of(root),
            db::now_ms(),
        ],
    )
    .map_err(sql)?;
    if access == Access::Read {
        agent_reach::forget_once(agent, root);
    }
    for grant in file_grants::live_on(&work, agent)? {
        if grant.root != root {
            continue;
        }
        if access == Access::Read {
            file_grants::revoke_on(&work, &grant.id, db::now_ms())?;
        } else {
            file_grants::keep(&work, agent, root, Caps::Read, "")?;
        }
    }
    work.commit().map_err(sql)
}

/// Forgets every answer about one folder, so the agent has to ask again.
pub(crate) fn forget(connection: &Connection, agent: &str, root: &Path) -> Result<(), String> {
    let work = connection.unchecked_transaction().map_err(sql)?;
    clear(&work, agent, root, None)?;
    agent_reach::forget_once(agent, root);
    for grant in file_grants::live_on(&work, agent)? {
        if grant.root == root {
            file_grants::revoke_on(&work, &grant.id, db::now_ms())?;
        }
    }
    work.commit().map_err(sql)
}

/// Writes down where a closed folder is now, once nothing is left at the place it was closed at.
pub(crate) fn follow(connection: &Connection, refusal: &Refusal, now: &Path) -> Result<(), String> {
    if refusal.root == now
        || !matches!(
            misty_core::files::disk::agent_finds_folder(&refusal.root),
            Ok(None)
        )
    {
        return Ok(());
    }
    connection
        .execute(
            "UPDATE OR REPLACE agent_file_refusals SET root = ?4
             WHERE agent_id = ?1 AND computer = '' AND root = ?2 AND access = ?3",
            params![
                refusal.agent_id,
                refusal.root.to_string_lossy(),
                access_text(refusal.access),
                now.to_string_lossy(),
            ],
        )
        .map_err(sql)?;
    Ok(())
}

/// What an agent may do with one folder, in the words of the settings list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Allowed {
    /// Read and change.
    Change,
    /// Read. The person is asked before a change.
    Ask,
    /// Read, and never change.
    Read,
    /// The person is asked before reading. Never change.
    NeverChange,
    Nothing,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderAccess {
    pub agent_id: String,
    pub path: String,
    pub allowed: Allowed,
}

fn listed(connection: &Connection, agent: Option<&str>) -> Result<Vec<FolderAccess>, String> {
    #[derive(Default)]
    struct Answers {
        given: Option<Caps>,
        read: bool,
        change: bool,
    }
    let mut folders: BTreeMap<(String, PathBuf), Answers> = BTreeMap::new();
    for grant in file_grants::listed_on(connection, agent, false)? {
        folders
            .entry((grant.agent_id, grant.root))
            .or_default()
            .given = Some(grant.caps);
    }
    for refusal in all_refusals(connection, agent)? {
        let answers = folders.entry((refusal.agent_id, refusal.root)).or_default();
        match refusal.access {
            Access::Read => answers.read = true,
            Access::Write => answers.change = true,
        }
    }
    Ok(folders
        .into_iter()
        .map(|((agent_id, root), answers)| FolderAccess {
            agent_id,
            path: root.to_string_lossy().into_owned(),
            allowed: match answers {
                Answers { read: true, .. } => Allowed::Nothing,
                Answers {
                    given: Some(Caps::ReadWrite),
                    ..
                } => Allowed::Change,
                Answers {
                    given: Some(Caps::Read),
                    change,
                    ..
                } => {
                    if change {
                        Allowed::Read
                    } else {
                        Allowed::Ask
                    }
                }
                Answers { given: None, .. } => Allowed::NeverChange,
            },
        })
        .collect())
}

/// What an agent may do with a folder, when the person answered about it.
fn answered(connection: &Connection, agent: &str, root: &Path) -> Result<Option<Allowed>, String> {
    Ok(listed(connection, Some(agent))?
        .into_iter()
        .find(|folder| Path::new(&folder.path) == root)
        .map(|folder| folder.allowed))
}

/// Whether an agent lets go of something when an answer changes to `now`, or is forgotten.
fn lower(before: Option<Allowed>, now: Option<Allowed>) -> bool {
    // `Allowed` goes from the most to the least.
    let reads = |allowed: Option<Allowed>| allowed.is_some_and(|allowed| allowed <= Allowed::Read);
    match now {
        Some(now) => before.is_some_and(|before| now > before),
        None => reads(before),
    }
}

fn set(connection: &Connection, agent: &str, root: &Path, allowed: Allowed) -> Result<(), String> {
    // A window may only change an answer that is there, so it can't open a folder by naming it.
    if answered(connection, agent, root)?.is_none() {
        return Err("That folder isn't in the list any more.".into());
    }
    match allowed {
        Allowed::Nothing => return refuse(connection, agent, root, Access::Read),
        Allowed::NeverChange => {
            forget(connection, agent, root)?;
            return refuse(connection, agent, root, Access::Write);
        }
        Allowed::Change | Allowed::Ask | Allowed::Read => {}
    }
    if misty_core::files::disk::agent_finds_folder(root)
        .ok()
        .flatten()
        != Some(true)
    {
        return Err("That folder isn't there any more.".into());
    }
    forget(connection, agent, root)?;
    let access = if allowed == Allowed::Change {
        Access::Write
    } else {
        Access::Read
    };
    allow(connection, agent, root, access)?;
    if allowed == Allowed::Read {
        refuse(connection, agent, root, Access::Write)?;
    }
    misty_core::files::allow_shared_folder(root, Access::Write);
    Ok(())
}

#[tauri::command]
pub async fn agent_folder_access_list(
    app: AppHandle,
    webview: Webview,
    agent_id: Option<String>,
) -> Result<Vec<FolderAccess>, String> {
    super::person_window(&webview)?;
    super::blocking(move || db::with(&app, |connection| listed(connection, agent_id.as_deref())))
        .await
}

#[tauri::command]
pub async fn agent_folder_access_set(
    app: AppHandle,
    webview: Webview,
    agent_id: String,
    path: String,
    allowed: Allowed,
) -> Result<(), String> {
    super::person_window(&webview)?;
    super::blocking(move || {
        let root = Path::new(&path);
        let before = db::with(&app, |connection| {
            let before = answered(connection, &agent_id, root)?;
            set(connection, &agent_id, root, allowed)?;
            Ok(before)
        })?;
        if lower(before, Some(allowed)) {
            file_grants::taken_back(&agent_id, root);
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn agent_folder_access_remove(
    app: AppHandle,
    webview: Webview,
    agent_id: String,
    path: String,
) -> Result<(), String> {
    super::person_window(&webview)?;
    super::blocking(move || {
        let root = Path::new(&path);
        let before = db::with(&app, |connection| {
            let before = answered(connection, &agent_id, root)?;
            forget(connection, &agent_id, root)?;
            Ok(before)
        })?;
        if lower(before, None) {
            file_grants::taken_back(&agent_id, root);
        }
        Ok(())
    })
    .await
}

#[cfg(all(test, unix))]
#[path = "agent_access_tests.rs"]
mod tests;
