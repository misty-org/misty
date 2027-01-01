//! Folders the person gives an agent access to. A grant names one agent, one folder, and whether
//! it may change things there or only read. It is given once and kept until the person removes it;
//! nothing about it runs out. Outside those folders and its own chat folder an agent has to ask
//! (`files/agent_ask.rs`), and a no is kept in `files/agent_access.rs`. The person's own windows
//! may open such a folder too, so its versions and an agent's changes there can be looked over. A
//! removed grant stays as a row marked removed, so the changes an agent made there while it had
//! access still show. Grants live in `misty.db` on this computer and never sync.

use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Caps {
    Read,
    ReadWrite,
}

impl Caps {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::ReadWrite => "read_write",
        }
    }

    pub fn parse(text: &str) -> Self {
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
        crate::starts::files::agent_authorize::inside(path, &self.root)
    }
}

pub fn row(row: &Row<'_>) -> rusqlite::Result<Grant> {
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

pub fn sql(error: rusqlite::Error) -> String {
    format!("Misty couldn't keep its folder grants: {error}")
}

pub fn live_on(connection: &Connection, agent_id: &str) -> Result<Vec<Grant>, String> {
    listed_on(connection, Some(agent_id), false)
}

pub fn listed_on(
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
