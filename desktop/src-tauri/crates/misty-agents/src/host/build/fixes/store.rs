//! What Misty keeps about each chat's pull request, so that it goes on after a restart. One chat has one row, and every
//! change reads it, changes it and writes it back under one lock.

use std::sync::PoisonError;

use misty_core::project::forge::watch::{ChecksState, PullState};
use rusqlite::{params, Connection, OptionalExtension as _};
use serde::{Deserialize, Serialize};

use super::super::{now, RemoteControl};

const TABLES: &str = "
CREATE TABLE IF NOT EXISTS build_pulls (
    account TEXT NOT NULL, conversation TEXT NOT NULL, repository TEXT NOT NULL, number INTEGER NOT NULL,
    next_look INTEGER NOT NULL, row TEXT NOT NULL, PRIMARY KEY (account, conversation));
CREATE INDEX IF NOT EXISTS build_pulls_due ON build_pulls (account, next_look);
CREATE TABLE IF NOT EXISTS build_pulls_unlinked (
    account TEXT NOT NULL, conversation TEXT NOT NULL, number INTEGER NOT NULL,
    PRIMARY KEY (account, conversation, number));
CREATE TABLE IF NOT EXISTS build_pull_folders (
    account TEXT NOT NULL, shared TEXT NOT NULL, defaults TEXT NOT NULL, PRIMARY KEY (account, shared));";

/// Never looked at again by itself.
pub(super) const NEVER: i64 = i64::MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Stage {
    #[default]
    Off,
    Watching,
    Working,
    Stopped,
    Finished,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum MergeStage {
    #[default]
    Off,
    Waiting,
    Queued,
    Stopped,
    Merged,
}

/// The pull request as it was last read.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Seen {
    pub url: String,
    pub title: String,
    pub head: String,
    pub head_sha: String,
    pub base: String,
    pub default_branch: String,
    pub state: PullState,
    pub checks: ChecksState,
    pub conflicts: bool,
    pub open_comments: usize,
    pub ready: bool,
    pub failing: Vec<String>,
    pub methods: Vec<String>,
    pub method: String,
    pub from_fork: bool,
    pub may_push: bool,
    /// The last time it left the merge queue.
    pub left_queue: String,
    /// What it waits for besides Misty, such as a review.
    pub waits: String,
    pub at: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PassKind {
    #[default]
    Auto,
    /// The owner pressed Fix checks. It needs no switch, and nothing follows it.
    Once,
}

/// One turn of the chat for its pull request.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Pass {
    pub kind: PassKind,
    pub family: String,
    /// The commit it started from.
    pub seen: String,
    pub blockers: Vec<String>,
    /// Review threads with the file each is on.
    pub threads: Vec<(String, String)>,
    pub reviews: Vec<String>,
    pub message: String,
    pub began: i64,
    /// How often nothing was found of it anymore.
    #[serde(default)]
    pub missing: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Row {
    pub conversation: String,
    /// `github.com/owner/name`.
    pub repository: String,
    /// The repository on this computer, the same for all of its worktrees.
    pub shared: String,
    pub folder: String,
    pub number: u64,
    pub auto_fix: bool,
    pub auto_merge: bool,
    /// The owner's choice, or empty for the repository's own.
    pub method: String,
    pub seen: Option<Seen>,
    pub problem: String,
    /// Reads that failed in a row.
    pub misses: u32,
    pub stage: Stage,
    pub why: String,
    /// The commit at which auto-fix stopped. A newer one starts it again. Empty when only the owner can.
    pub stopped_at: String,
    /// Passes since a person last did something.
    pub passes: u32,
    /// Counts every pass there ever was, so that two never have the same key.
    pub serial: u64,
    pub pass: Option<Pass>,
    /// What the last pushed pass was for, as long as nothing shows that it helped.
    pub tried: Vec<String>,
    /// Comments a pass has answered or left to the owner.
    pub handled: Vec<String>,
    pub merge_stage: MergeStage,
    pub merge_why: String,
    pub merge_tries: u32,
    /// How often Misty put it into the merge queue.
    pub queued: u32,
    /// The removal from the queue that is already dealt with.
    pub queue_seen: String,
    /// Since when the newest commit is the newest, and whether an earlier one had checks.
    pub head_since: i64,
    pub had_checks: bool,
    pub next_look: i64,
}

/// What new pull requests of a repository start with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Defaults {
    pub auto_fix: bool,
    pub auto_merge: bool,
    pub method: Option<String>,
    pub bots: Vec<String>,
}

fn plain(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn read(db: &Connection, account: &str, conversation: &str) -> Result<Option<Row>, String> {
    let raw: Option<String> = db
        .query_row(
            "SELECT row FROM build_pulls WHERE account = ?1 AND conversation = ?2",
            params![account, conversation],
            |row| row.get(0),
        )
        .optional()
        .map_err(plain)?;
    raw.map(|raw| serde_json::from_str(&raw).map_err(plain))
        .transpose()
}

fn write(db: &Connection, account: &str, row: &Row) -> Result<(), String> {
    db.execute(
        "INSERT OR REPLACE INTO build_pulls (account, conversation, repository, number, next_look, row)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            account,
            row.conversation,
            row.repository,
            i64::try_from(row.number).map_err(plain)?,
            row.next_look,
            serde_json::to_string(row).map_err(plain)?
        ],
    )
    .map(|_| ())
    .map_err(plain)
}

impl RemoteControl {
    fn pulls_db(&self) -> Result<(Connection, String), String> {
        let account = self.account_id();
        if account.is_empty() {
            return Err("Sign in to Misty first.".into());
        }
        Ok((self.build.open(TABLES)?, account))
    }

    pub(super) fn pull_row(&self, conversation: &str) -> Result<Option<Row>, String> {
        let (db, account) = self.pulls_db()?;
        read(&db, &account, conversation)
    }

    /// Changes a chat's row as it is now, and answers with the new one and what `change` answered. Nothing happens when
    /// the chat has no pull request any more.
    pub(super) fn change_pull<T>(
        &self,
        conversation: &str,
        change: impl FnOnce(&mut Row) -> T,
    ) -> Result<Option<(Row, T)>, String> {
        let _one = self
            .build
            .fixes
            .writing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (db, account) = self.pulls_db()?;
        let Some(mut row) = read(&db, &account, conversation)? else {
            return Ok(None);
        };
        let answer = change(&mut row);
        write(&db, &account, &row)?;
        Ok(Some((row, answer)))
    }

    pub(super) fn save_pull(&self, row: &Row) -> Result<(), String> {
        let _one = self
            .build
            .fixes
            .writing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (db, account) = self.pulls_db()?;
        write(&db, &account, row)
    }

    /// Takes a chat's pull request away. `keep_apart` remembers it, so that it isn't linked again by itself.
    pub(super) fn forget_pull(&self, conversation: &str, keep_apart: bool) -> Result<(), String> {
        let _one = self
            .build
            .fixes
            .writing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (db, account) = self.pulls_db()?;
        if keep_apart {
            db.execute(
                "INSERT OR IGNORE INTO build_pulls_unlinked (account, conversation, number)
                 SELECT account, conversation, number FROM build_pulls WHERE account = ?1 AND conversation = ?2",
                params![account, conversation],
            )
            .map_err(plain)?;
        }
        db.execute(
            "DELETE FROM build_pulls WHERE account = ?1 AND conversation = ?2",
            params![account, conversation],
        )
        .map(|_| ())
        .map_err(plain)
    }

    pub(super) fn was_unlinked(&self, conversation: &str, number: u64) -> Result<bool, String> {
        let (db, account) = self.pulls_db()?;
        db.query_row(
            "SELECT 1 FROM build_pulls_unlinked WHERE account = ?1 AND conversation = ?2 AND number = ?3",
            params![account, conversation, i64::try_from(number).map_err(plain)?],
            |_| Ok(()),
        )
        .optional()
        .map(|found| found.is_some())
        .map_err(plain)
    }

    pub(super) fn link_again(&self, conversation: &str, number: u64) -> Result<(), String> {
        let (db, account) = self.pulls_db()?;
        db.execute(
            "DELETE FROM build_pulls_unlinked WHERE account = ?1 AND conversation = ?2 AND number = ?3",
            params![account, conversation, i64::try_from(number).map_err(plain)?],
        )
        .map(|_| ())
        .map_err(plain)
    }

    /// The other chats that have the same pull request.
    pub(super) fn others_with_pull(&self, row: &Row) -> Result<Vec<Row>, String> {
        let (db, account) = self.pulls_db()?;
        let mut asked = db
            .prepare(
                "SELECT row FROM build_pulls WHERE account = ?1 AND repository = ?2 COLLATE NOCASE AND number = ?3
                 AND conversation <> ?4",
            )
            .map_err(plain)?;
        let found = asked
            .query_map(
                params![
                    account,
                    row.repository,
                    i64::try_from(row.number).map_err(plain)?,
                    row.conversation
                ],
                |row| row.get::<_, String>(0),
            )
            .map_err(plain)?;
        found
            .map(|raw| serde_json::from_str(&raw.map_err(plain)?).map_err(plain))
            .collect()
    }

    pub(super) fn due_pulls(&self) -> Result<Vec<Row>, String> {
        let (db, account) = self.pulls_db()?;
        let mut asked = db
            .prepare("SELECT row FROM build_pulls WHERE account = ?1 AND next_look <= ?2 ORDER BY next_look")
            .map_err(plain)?;
        let found = asked
            .query_map(params![account, now()], |row| row.get::<_, String>(0))
            .map_err(plain)?;
        // A row this version can't read is left alone.
        Ok(found
            .flatten()
            .filter_map(|raw| serde_json::from_str(&raw).ok())
            .collect())
    }

    pub(super) fn pull_defaults(&self, shared: &str) -> Result<Defaults, String> {
        let (db, account) = self.pulls_db()?;
        let raw: Option<String> = db
            .query_row(
                "SELECT defaults FROM build_pull_folders WHERE account = ?1 AND shared = ?2",
                params![account, shared],
                |row| row.get(0),
            )
            .optional()
            .map_err(plain)?;
        raw.map_or_else(
            || Ok(Defaults::default()),
            |raw| serde_json::from_str(&raw).map_err(plain),
        )
    }

    pub(super) fn save_pull_defaults(
        &self,
        shared: &str,
        defaults: &Defaults,
    ) -> Result<(), String> {
        let (db, account) = self.pulls_db()?;
        db.execute(
            "INSERT OR REPLACE INTO build_pull_folders (account, shared, defaults) VALUES (?1, ?2, ?3)",
            params![account, shared, serde_json::to_string(defaults).map_err(plain)?],
        )
        .map(|_| ())
        .map_err(plain)
    }
}
