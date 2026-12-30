//! What is written down about chats' computers: where each chat runs, how big its computer is, and which folders it
//! writes into.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension as _};
use serde::{Deserialize, Serialize};

use super::super::{now, RemoteControl};

pub(super) const TABLES: &str = "CREATE TABLE IF NOT EXISTS build_machines (
    account TEXT NOT NULL, conversation TEXT NOT NULL, folder TEXT NOT NULL, checkout TEXT NOT NULL,
    place TEXT NOT NULL, size TEXT NOT NULL, grew_from TEXT NOT NULL DEFAULT '', setup TEXT NOT NULL DEFAULT '',
    removed INTEGER NOT NULL DEFAULT 0, moved_to TEXT NOT NULL DEFAULT '', last_saved INTEGER,
    left_out TEXT NOT NULL DEFAULT '[]', missing TEXT NOT NULL DEFAULT '[]', updated_at INTEGER NOT NULL,
    PRIMARY KEY (account, conversation));
CREATE TABLE IF NOT EXISTS build_machine_folders (
    checkout TEXT NOT NULL PRIMARY KEY, account TEXT NOT NULL, conversation TEXT NOT NULL, folder TEXT NOT NULL,
    main INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS build_machine_places (
    account TEXT NOT NULL, folder TEXT NOT NULL, place TEXT NOT NULL, size TEXT NOT NULL,
    PRIMARY KEY (account, folder));
CREATE TABLE IF NOT EXISTS build_machine_approved (
    account TEXT NOT NULL, folder TEXT NOT NULL, commands TEXT NOT NULL, at INTEGER NOT NULL,
    PRIMARY KEY (account, folder));
CREATE TABLE IF NOT EXISTS build_machine_setups (
    account TEXT NOT NULL, folder TEXT NOT NULL, version INTEGER NOT NULL, created_at INTEGER NOT NULL,
    bytes INTEGER NOT NULL DEFAULT 0, commands TEXT NOT NULL, disk TEXT NOT NULL, disk_mib INTEGER NOT NULL,
    system TEXT NOT NULL DEFAULT '', state TEXT NOT NULL, log TEXT NOT NULL DEFAULT '',
    current INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (account, folder, version));
CREATE TABLE IF NOT EXISTS build_machine_samples (
    account TEXT NOT NULL, conversation TEXT NOT NULL, at INTEGER NOT NULL, cpu REAL NOT NULL,
    memory_mib INTEGER NOT NULL, disk_mib INTEGER NOT NULL, PRIMARY KEY (account, conversation, at));
CREATE TABLE IF NOT EXISTS build_machine_recordings (
    account TEXT NOT NULL, conversation TEXT NOT NULL, id TEXT NOT NULL, label TEXT NOT NULL,
    started_at INTEGER NOT NULL, seconds REAL NOT NULL, steps TEXT NOT NULL, path TEXT NOT NULL,
    PRIMARY KEY (account, conversation, id));
CREATE TABLE IF NOT EXISTS build_machine_variables (
    account TEXT NOT NULL, folder TEXT NOT NULL, name TEXT NOT NULL, updated_at INTEGER NOT NULL,
    PRIMARY KEY (account, folder, name));
CREATE TABLE IF NOT EXISTS build_machine_hosts (
    account TEXT NOT NULL, folder TEXT NOT NULL, hosts TEXT NOT NULL, PRIMARY KEY (account, folder));";

pub(super) fn said(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub(super) fn open(control: &RemoteControl) -> Result<(Connection, String), String> {
    let account = control.account_id();
    if account.is_empty() {
        return Err("Sign in to Misty first.".into());
    }
    Ok((control.build.open(TABLES)?, account))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Place {
    Folder,
    Worktree,
    Machine,
}

impl Place {
    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Worktree => "worktree",
            Self::Machine => "machine",
        }
    }

    pub(super) fn read(word: &str) -> Option<Self> {
        [Self::Folder, Self::Worktree, Self::Machine]
            .into_iter()
            .find(|place| place.word() == word)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Size {
    Small,
    Medium,
    Large,
    ExtraLarge,
}

impl Size {
    pub(super) const ALL: [Self; 4] = [Self::Small, Self::Medium, Self::Large, Self::ExtraLarge];
    pub(super) const USUAL: Self = Self::Medium;

    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
            Self::ExtraLarge => "extra_large",
        }
    }

    pub(super) fn read(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.word() == word)
    }

    pub(super) fn next(self) -> Option<Self> {
        let at = Self::ALL.iter().position(|size| *size == self)?;
        Self::ALL.get(at + 1).copied()
    }

    pub(super) fn room(self) -> crate::host::bots::bot_machine::Room {
        let (cpus, memory_mib, disk_mib) = match self {
            Self::Small => (2, 2048, 8 * 1024),
            Self::Medium => (4, 4096, 16 * 1024),
            Self::Large => (6, 8192, 32 * 1024),
            Self::ExtraLarge => (8, 16_384, 64 * 1024),
        };
        let here = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
        crate::host::bots::bot_machine::Room {
            cpus: cpus.min(u8::try_from(here).unwrap_or(u8::MAX)),
            memory_mib,
            disk_mib,
        }
    }
}

/// A chat that has, or had, a place of its own choosing.
#[derive(Debug, Clone)]
pub(super) struct Kept {
    pub conversation: String,
    pub folder: String,
    pub checkout: String,
    pub place: Place,
    pub size: Size,
    pub grew_from: Option<Size>,
    /// The setup commands this computer's disk has behind it.
    pub setup: String,
    pub removed: bool,
    pub moved_to: String,
    pub last_saved: Option<i64>,
    pub left_out: Vec<String>,
    pub missing: Vec<String>,
}

const COLUMNS: &str = "conversation, folder, checkout, place, size, grew_from, setup, removed, moved_to, last_saved, left_out, missing";

fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Kept> {
    let words = |at: usize| row.get::<_, String>(at);
    let list =
        |at: usize| Ok::<_, rusqlite::Error>(serde_json::from_str(&words(at)?).unwrap_or_default());
    Ok(Kept {
        conversation: words(0)?,
        folder: words(1)?,
        checkout: words(2)?,
        // A place that can't be read is the closed one: then nothing runs on this computer by mistake.
        place: Place::read(&words(3)?).unwrap_or(Place::Machine),
        size: Size::read(&words(4)?).unwrap_or(Size::USUAL),
        grew_from: Size::read(&words(5)?),
        setup: words(6)?,
        removed: row.get(7)?,
        moved_to: words(8)?,
        last_saved: row.get(9)?,
        left_out: list(10)?,
        missing: list(11)?,
    })
}

pub(super) fn kept(control: &RemoteControl, conversation: &str) -> Result<Option<Kept>, String> {
    let (db, account) = open(control)?;
    db.query_row(
        &format!("SELECT {COLUMNS} FROM build_machines WHERE account = ?1 AND conversation = ?2"),
        params![account, conversation],
        read,
    )
    .optional()
    .map_err(said)
}

/// Every chat of every account, for the start of the program.
pub(super) fn all(control: &RemoteControl) -> Result<Vec<Kept>, String> {
    let db = control.build.open(TABLES)?;
    let mut found = db
        .prepare(&format!("SELECT {COLUMNS} FROM build_machines"))
        .map_err(said)?;
    let rows = found.query_map([], read).map_err(said)?;
    rows.collect::<Result<_, _>>().map_err(said)
}

/// This account's chats that have a computer.
pub(super) fn mine(control: &RemoteControl) -> Result<Vec<Kept>, String> {
    let (db, account) = open(control)?;
    let mut found = db
        .prepare(&format!(
            "SELECT {COLUMNS} FROM build_machines WHERE account = ?1 AND place = 'machine' AND removed = 0"
        ))
        .map_err(said)?;
    let rows = found.query_map(params![account], read).map_err(said)?;
    rows.collect::<Result<_, _>>().map_err(said)
}

pub(super) fn save(control: &RemoteControl, chat: &Kept) -> Result<(), String> {
    let (db, account) = open(control)?;
    db.execute(
        "INSERT INTO build_machines (account, conversation, folder, checkout, place, size, grew_from, setup, removed,
            moved_to, last_saved, left_out, missing, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT (account, conversation) DO UPDATE SET folder = ?3, checkout = ?4, place = ?5, size = ?6,
            grew_from = ?7, setup = ?8, removed = ?9, moved_to = ?10, last_saved = ?11, left_out = ?12, missing = ?13,
            updated_at = ?14",
        params![
            account,
            chat.conversation,
            chat.folder,
            chat.checkout,
            chat.place.word(),
            chat.size.word(),
            chat.grew_from.map_or("", Size::word),
            chat.setup,
            chat.removed,
            chat.moved_to,
            chat.last_saved,
            serde_json::to_string(&chat.left_out).map_err(said)?,
            serde_json::to_string(&chat.missing).map_err(said)?,
            now()
        ],
    )
    .map(drop)
    .map_err(said)
}

/// Changes what is kept about a chat, as it is now and not as it was when some longer work began.
pub(super) fn change(
    control: &RemoteControl,
    conversation: &str,
    with: impl FnOnce(&mut Kept),
) -> Result<(), String> {
    let Some(mut chat) = kept(control, conversation)? else {
        return Ok(());
    };
    with(&mut chat);
    save(control, &chat)
}

/// A folder of the owner's that a chat's computer writes back into.
#[derive(Debug, Clone)]
pub(super) struct Repository {
    pub folder: String,
    pub checkout: String,
    pub main: bool,
}

pub(super) fn repositories(
    control: &RemoteControl,
    conversation: &str,
) -> Result<Vec<Repository>, String> {
    let (db, account) = open(control)?;
    let mut found = db
        .prepare(
            "SELECT folder, checkout, main FROM build_machine_folders
             WHERE account = ?1 AND conversation = ?2 ORDER BY main DESC, rowid",
        )
        .map_err(said)?;
    let rows = found
        .query_map(params![account, conversation], |row| {
            Ok(Repository {
                folder: row.get(0)?,
                checkout: row.get(1)?,
                main: row.get(2)?,
            })
        })
        .map_err(said)?;
    rows.collect::<Result<_, _>>().map_err(said)
}

/// Whether two computers that write back into these folders would write into the same files. A worktree lies in its
/// project's folder and still has files of its own.
fn overlap(one: &str, other: &str) -> bool {
    let (one, other) = (Path::new(one), Path::new(other));
    let apart = |inside: &Path| {
        inside
            .components()
            .next()
            .is_some_and(|first| first.as_os_str() == ".worktrees")
    };
    let holds =
        |outer: &Path, inner: &Path| inner.strip_prefix(outer).is_ok_and(|inside| !apart(inside));
    holds(one, other) || holds(other, one)
}

/// The other chats whose computers write into this folder, or into a part of it.
pub(super) fn others_in(
    db: &Connection,
    account: &str,
    conversation: &str,
    checkout: &str,
) -> Result<Vec<(String, String)>, String> {
    let mut found = db
        .prepare("SELECT checkout, account, conversation FROM build_machine_folders")
        .map_err(said)?;
    let rows = found
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(said)?;
    let mut others = Vec::new();
    for row in rows {
        let (known, whose, chat) = row.map_err(said)?;
        if (whose != account || chat != conversation) && overlap(&known, checkout) {
            others.push((whose, chat));
        }
    }
    Ok(others)
}

/// Takes a folder for one chat's computer. Only one can have it, so two computers never write back into the same files.
pub(super) fn claim(
    control: &RemoteControl,
    conversation: &str,
    wanted: &Repository,
) -> Result<(), String> {
    let (mut db, account) = open(control)?;
    let change = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(said)?;
    if !others_in(&change, &account, conversation, &wanted.checkout)?.is_empty() {
        return Err(TAKEN.into());
    }
    if wanted.main {
        change
            .execute(
                "DELETE FROM build_machine_folders
                 WHERE account = ?1 AND conversation = ?2 AND main = 1 AND checkout <> ?3",
                params![account, conversation, wanted.checkout],
            )
            .map_err(said)?;
    }
    change
        .execute(
            "INSERT OR IGNORE INTO build_machine_folders (checkout, account, conversation, folder, main)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![wanted.checkout, account, conversation, wanted.folder, wanted.main],
        )
        .map_err(said)?;
    change.commit().map_err(said)
}

pub(super) const TAKEN: &str = "Another chat's own computer already works in this folder, and two can't write into the same files. Give this chat a worktree, or remove the other chat's computer first.";

pub(super) fn let_go(control: &RemoteControl, conversation: &str) -> Result<(), String> {
    let (db, account) = open(control)?;
    db.execute(
        "DELETE FROM build_machine_folders WHERE account = ?1 AND conversation = ?2",
        params![account, conversation],
    )
    .map(drop)
    .map_err(said)
}

pub(super) fn folder_choice(
    control: &RemoteControl,
    folder: &str,
) -> Result<(Place, Size), String> {
    let (db, account) = open(control)?;
    let found: Option<(String, String)> = db
        .query_row(
            "SELECT place, size FROM build_machine_places WHERE account = ?1 AND folder = ?2",
            params![account, folder],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(said)?;
    Ok(found.map_or((Place::Folder, Size::USUAL), |(place, size)| {
        (
            Place::read(&place).unwrap_or(Place::Folder),
            Size::read(&size).unwrap_or(Size::USUAL),
        )
    }))
}

pub(super) fn choose_for_folder(
    control: &RemoteControl,
    folder: &str,
    place: Place,
    size: Size,
) -> Result<(), String> {
    let (db, account) = open(control)?;
    db.execute(
        "INSERT INTO build_machine_places (account, folder, place, size) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (account, folder) DO UPDATE SET place = ?3, size = ?4",
        params![account, folder, place.word(), size.word()],
    )
    .map(drop)
    .map_err(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_in_another_ones_is_the_same_files_except_for_a_worktree() {
        assert!(overlap("/work/app", "/work/app"));
        assert!(overlap("/work/app", "/work/app/web"));
        assert!(overlap("/work/app/web", "/work/app"));
        assert!(!overlap("/work/app", "/work/app/.worktrees/one"));
        assert!(!overlap(
            "/work/app/.worktrees/one",
            "/work/app/.worktrees/two"
        ));
        assert!(!overlap("/work/app", "/work/application"));
    }

    #[test]
    fn a_size_moves_up_one_at_a_time_and_not_past_the_last() {
        assert_eq!(Size::Small.next(), Some(Size::Medium));
        assert_eq!(Size::ExtraLarge.next(), None);
        assert_eq!(Size::read("extra_large"), Some(Size::ExtraLarge));
    }
}
