//! The folders the person closed to an agent, kept beside the ones they gave it
//! (`agents/file_grants.rs`), and the one list of both that Settings shows. A no to reading closes
//! the folder and what is in it; a no to changing leaves reading as it was. A no follows its folder
//! when the folder is moved or renamed. Between a yes and a no the one nearer to the item counts,
//! and a folder never has a yes and a no for the same thing: giving either takes the other away.

use misty_core::files::disk::{settle, WalkFor};
use misty_core::files::Access;
use rusqlite::{params, Connection, Row};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub agent_id: String,
    pub root: PathBuf,
    /// `Read` closes the folder. `Write` closes it only to changes.
    pub access: Access,
    pub identity: Option<String>,
    pub created_at: i64,
}

impl Refusal {
    pub fn closes(&self, access: Access) -> bool {
        self.access == Access::Read || access == Access::Write
    }
}

pub fn access_text(access: Access) -> &'static str {
    match access {
        Access::Read => "read",
        Access::Write => "change",
    }
}

pub fn sql(error: rusqlite::Error) -> String {
    format!("Misty couldn't keep what this agent may open: {error}")
}

/// What stays the same about a folder when it is renamed or moved. None when it isn't there.
pub fn identity_of(folder: &Path) -> Option<String> {
    misty_core::files::disk::without_agent_shut(|| settle::identity(folder, WalkFor::Agent))
        .ok()
        .flatten()
}

/// Where a closed folder went, when something else or nothing is at its place now.
pub fn moved_to(refusal: &Refusal) -> Option<PathBuf> {
    let identity = refusal.identity.as_deref()?;
    if identity_of(&refusal.root).as_deref() == Some(identity) {
        return None;
    }
    misty_core::files::disk::without_agent_shut(|| {
        settle::moved_from(&refusal.root, identity, WalkFor::Agent)
    })
}

pub fn row(row: &Row<'_>) -> rusqlite::Result<Refusal> {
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
pub fn all_refusals(connection: &Connection, agent: Option<&str>) -> Result<Vec<Refusal>, String> {
    connection
        .prepare(
            "SELECT * FROM agent_file_refusals
             WHERE computer = '' AND (?1 IS NULL OR agent_id = ?1)",
        )
        .and_then(|mut statement| statement.query_map(params![agent], row)?.collect())
        .map_err(sql)
}

/// The folders that are closed to an agent.
pub fn refusals(connection: &Connection, agent: &str) -> Result<Vec<Refusal>, String> {
    all_refusals(connection, Some(agent))
}

/// Writes down where a closed folder is now, once nothing is left at the place it was closed at.
pub fn follow(connection: &Connection, refusal: &Refusal, now: &Path) -> Result<(), String> {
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
