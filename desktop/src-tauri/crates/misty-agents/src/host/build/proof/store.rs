//! The proof of each chat, kept on this computer.

use std::path::PathBuf;
use std::sync::PoisonError;

use rusqlite::{params, Connection, OptionalExtension as _, Row};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use super::super::{now, Caller, RemoteControl};
use misty_core::files::fs;

const TABLES: &str = "
CREATE TABLE IF NOT EXISTS build_proof_checks (
    account TEXT NOT NULL, conversation TEXT NOT NULL, id TEXT NOT NULL, kind TEXT NOT NULL, label TEXT NOT NULL,
    argv TEXT NOT NULL, cwd TEXT NOT NULL, state TEXT NOT NULL, exit_code INTEGER, seconds INTEGER NOT NULL DEFAULT 0,
    commit_id TEXT NOT NULL, tree TEXT NOT NULL, changed_files INTEGER NOT NULL, on_machine INTEGER NOT NULL,
    output TEXT NOT NULL DEFAULT '', cut INTEGER NOT NULL DEFAULT 0, started_at INTEGER NOT NULL,
    PRIMARY KEY (account, conversation, id));
CREATE TABLE IF NOT EXISTS build_proof_pictures (
    account TEXT NOT NULL, conversation TEXT NOT NULL, id TEXT NOT NULL, label TEXT NOT NULL, media TEXT NOT NULL,
    bytes INTEGER NOT NULL, file TEXT NOT NULL, tree TEXT NOT NULL, added_at INTEGER NOT NULL,
    PRIMARY KEY (account, conversation, id));
CREATE TABLE IF NOT EXISTS build_proof_items (
    account TEXT NOT NULL, conversation TEXT NOT NULL, id TEXT NOT NULL, label TEXT NOT NULL,
    done INTEGER NOT NULL DEFAULT 0, proof_ids TEXT NOT NULL DEFAULT '[]', skipped TEXT NOT NULL DEFAULT '',
    reviewed_at INTEGER, added_at INTEGER NOT NULL, PRIMARY KEY (account, conversation, id));";

/// Older checks beyond this are forgotten, except those an item of the checklist names.
const MOST_CHECKS: i64 = 40;

fn plain(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[derive(Clone, Debug)]
pub(super) struct Check {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub argv: Vec<String>,
    pub cwd: String,
    pub state: String,
    pub exit_code: Option<i64>,
    pub seconds: i64,
    pub commit: String,
    /// What the folder held when the command began.
    pub tree: String,
    pub changed_files: bool,
    pub on_machine: bool,
    pub started_at: i64,
}

impl Check {
    /// It passed, and the code is still what it was.
    pub(super) fn proves(&self, tree: &str) -> bool {
        self.state == "passed" && self.fits(tree)
    }

    fn fits(&self, tree: &str) -> bool {
        !tree.is_empty() && self.tree == tree
    }

    fn shown(&self, tree: &str) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind,
            "label": self.label,
            "command": self.argv.join(" "),
            "state": self.state,
            "exit_code": self.exit_code,
            "seconds": self.seconds,
            "commit": self.commit,
            "changed_files": self.changed_files,
            "stale": self.state != "running" && !self.fits(tree),
            "on_machine": self.on_machine,
            "started_at": self.started_at,
        })
    }
}

#[derive(Clone, Debug)]
pub(super) struct Picture {
    pub id: String,
    pub label: String,
    /// Such as `image/png`.
    pub media: String,
    pub bytes: i64,
    /// Its name in this chat's folder of kept pictures.
    pub file: String,
    pub tree: String,
    pub added_at: i64,
}

#[derive(Clone, Debug)]
pub(super) struct Item {
    pub id: String,
    pub label: String,
    pub done: bool,
    pub proof_ids: Vec<String>,
    pub skipped: String,
    /// Written only by `review_item`.
    reviewed_at: Option<i64>,
    pub added_at: i64,
}

impl Item {
    pub(super) fn new(id: String, label: String, added_at: i64) -> Self {
        Self {
            id,
            label,
            done: false,
            proof_ids: Vec::new(),
            skipped: String::new(),
            reviewed_at: None,
            added_at,
        }
    }
}

/// Stands for a click of the owner. Only a `Caller` makes one, and an agent's tool call has none, so no tool can mark
/// anything as reviewed.
pub(super) struct ByPerson(());

impl ByPerson {
    pub(super) fn from(_asked_by: &Caller) -> Self {
        Self(())
    }
}

#[derive(Default)]
pub(super) struct Proof {
    pub checks: Vec<Check>,
    pub pictures: Vec<Picture>,
    pub items: Vec<Item>,
}

impl Proof {
    /// `ChatProof` in packages/work/src/build/proof.ts.
    pub(super) fn shown(&self, tree: &str) -> Value {
        json!({
            "checks": self.checks.iter().map(|check| check.shown(tree)).collect::<Vec<_>>(),
            "pictures": self.pictures.iter().map(|picture| json!({
                "id": picture.id,
                "label": picture.label,
                "kind": if picture.media.starts_with("video/") { "video" } else { "image" },
                "type": picture.media,
                "bytes": picture.bytes,
                "added_at": picture.added_at,
                "stale": tree.is_empty() || picture.tree != tree,
            })).collect::<Vec<_>>(),
            "items": self.items.iter().map(|item| json!({
                "id": item.id,
                "label": item.label,
                "done": item.done,
                "proof_ids": item.proof_ids,
                "stale": item.done && !self.checks.iter().any(|check| {
                    item.proof_ids.contains(&check.id) && check.proves(tree)
                }),
                "skipped": item.skipped,
                "reviewed": item.reviewed_at.is_some(),
                "reviewed_at": item.reviewed_at,
            })).collect::<Vec<_>>(),
        })
    }
}

fn a_check(row: &Row<'_>) -> rusqlite::Result<Check> {
    Ok(Check {
        id: row.get(0)?,
        kind: row.get(1)?,
        label: row.get(2)?,
        argv: serde_json::from_str(&row.get::<_, String>(3)?).unwrap_or_default(),
        cwd: row.get(4)?,
        state: row.get(5)?,
        exit_code: row.get(6)?,
        seconds: row.get(7)?,
        commit: row.get(8)?,
        tree: row.get(9)?,
        changed_files: row.get(10)?,
        on_machine: row.get(11)?,
        started_at: row.get(12)?,
    })
}

impl RemoteControl {
    fn proof_db(&self) -> Result<(Connection, String), String> {
        let account = self.account_id();
        if account.is_empty() {
            return Err("Sign in to Misty first.".into());
        }
        Ok((self.build.open(TABLES)?, account))
    }

    /// Commands an earlier start of this program ran ended with it.
    pub(super) fn end_lost_checks(&self) -> Result<(), String> {
        self.build
            .open(TABLES)?
            .execute(
                "UPDATE build_proof_checks SET state = 'stopped' WHERE state = 'running'",
                [],
            )
            .map(|_| ())
            .map_err(plain)
    }

    pub(super) fn proof_of(&self, conversation: &str) -> Result<Proof, String> {
        let (db, account) = self.proof_db()?;
        let mut checks = db
            .prepare(
                "SELECT id, kind, label, argv, cwd, state, exit_code, seconds, commit_id, tree, changed_files,
                 on_machine, started_at FROM build_proof_checks WHERE account = ?1 AND conversation = ?2
                 ORDER BY started_at DESC, rowid DESC",
            )
            .map_err(plain)?;
        let checks = checks
            .query_map(params![account, conversation], a_check)
            .map_err(plain)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(plain)?;
        let mut pictures = db
            .prepare(
                "SELECT id, label, media, bytes, file, tree, added_at FROM build_proof_pictures
                 WHERE account = ?1 AND conversation = ?2 ORDER BY added_at DESC, rowid DESC",
            )
            .map_err(plain)?;
        let pictures = pictures
            .query_map(params![account, conversation], |row| {
                Ok(Picture {
                    id: row.get(0)?,
                    label: row.get(1)?,
                    media: row.get(2)?,
                    bytes: row.get(3)?,
                    file: row.get(4)?,
                    tree: row.get(5)?,
                    added_at: row.get(6)?,
                })
            })
            .map_err(plain)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(plain)?;
        let mut items = db
            .prepare(
                "SELECT id, label, done, proof_ids, skipped, reviewed_at, added_at FROM build_proof_items
                 WHERE account = ?1 AND conversation = ?2 ORDER BY added_at, rowid",
            )
            .map_err(plain)?;
        let items = items
            .query_map(params![account, conversation], |row| {
                Ok(Item {
                    id: row.get(0)?,
                    label: row.get(1)?,
                    done: row.get(2)?,
                    proof_ids: serde_json::from_str(&row.get::<_, String>(3)?).unwrap_or_default(),
                    skipped: row.get(4)?,
                    reviewed_at: row.get(5)?,
                    added_at: row.get(6)?,
                })
            })
            .map_err(plain)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(plain)?;
        Ok(Proof {
            checks,
            pictures,
            items,
        })
    }

    pub(super) fn begin_check(&self, conversation: &str, check: &Check) -> Result<(), String> {
        let (db, account) = self.proof_db()?;
        db.execute(
            "INSERT INTO build_proof_checks (account, conversation, id, kind, label, argv, cwd, state, commit_id, tree,
             changed_files, on_machine, started_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'running', ?8, ?9, ?10, ?11, ?12)",
            params![
                account,
                conversation,
                check.id,
                check.kind,
                check.label,
                serde_json::to_string(&check.argv).map_err(plain)?,
                check.cwd,
                check.commit,
                check.tree,
                check.changed_files,
                check.on_machine,
                check.started_at
            ],
        )
        .map_err(plain)?;
        db.execute(
            "DELETE FROM build_proof_checks WHERE account = ?1 AND conversation = ?2 AND state <> 'running'
             AND id NOT IN (SELECT id FROM build_proof_checks WHERE account = ?1 AND conversation = ?2
                            ORDER BY started_at DESC, rowid DESC LIMIT ?3)
             AND NOT EXISTS (SELECT 1 FROM build_proof_items item, json_each(item.proof_ids) named
                             WHERE item.account = ?1 AND item.conversation = ?2 AND named.value = build_proof_checks.id)",
            params![account, conversation, MOST_CHECKS],
        )
        .map(|_| ())
        .map_err(plain)
    }

    /// Writes the end of a command down once. A command that was stopped stays stopped.
    pub(super) fn end_check(
        &self,
        conversation: &str,
        id: &str,
        state: &str,
        exit_code: Option<i32>,
        seconds: i64,
        output: (&str, bool),
    ) -> Result<(), String> {
        let (db, account) = self.proof_db()?;
        db.execute(
            "UPDATE build_proof_checks SET state = ?4, exit_code = ?5, seconds = ?6, output = ?7, cut = ?8
             WHERE account = ?1 AND conversation = ?2 AND id = ?3 AND state = 'running'",
            params![account, conversation, id, state, exit_code, seconds, output.0, output.1],
        )
        .map(|_| ())
        .map_err(plain)
    }

    pub(super) fn check_output(
        &self,
        conversation: &str,
        id: &str,
    ) -> Result<(String, bool), String> {
        let (db, account) = self.proof_db()?;
        db.query_row(
            "SELECT output, cut FROM build_proof_checks WHERE account = ?1 AND conversation = ?2 AND id = ?3",
            params![account, conversation, id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(plain)?
        .ok_or_else(|| "That check isn't kept any more.".into())
    }

    pub(super) fn save_picture(&self, conversation: &str, picture: &Picture) -> Result<(), String> {
        let (db, account) = self.proof_db()?;
        db.execute(
            "INSERT INTO build_proof_pictures (account, conversation, id, label, media, bytes, file, tree, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                account,
                conversation,
                picture.id,
                picture.label,
                picture.media,
                picture.bytes,
                picture.file,
                picture.tree,
                picture.added_at
            ],
        )
        .map(|_| ())
        .map_err(plain)
    }

    /// Keeps what an agent wrote into the checklist. Whatever changes about an item needs a new look by a person.
    pub(super) fn save_items(&self, conversation: &str, items: &[Item]) -> Result<(), String> {
        let _one = self
            .build
            .proof
            .writing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (mut db, account) = self.proof_db()?;
        let all = db.transaction().map_err(plain)?;
        for item in items {
            let proof_ids = serde_json::to_string(&item.proof_ids).map_err(plain)?;
            all.execute(
                "INSERT INTO build_proof_items (account, conversation, id, label, done, proof_ids, skipped, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (account, conversation, id) DO UPDATE SET
                   reviewed_at = CASE WHEN label = excluded.label AND done = excluded.done
                     AND proof_ids = excluded.proof_ids AND skipped = excluded.skipped THEN reviewed_at END,
                   label = excluded.label, done = excluded.done, proof_ids = excluded.proof_ids,
                   skipped = excluded.skipped",
                params![
                    account,
                    conversation,
                    item.id,
                    item.label,
                    item.done,
                    proof_ids,
                    item.skipped,
                    item.added_at
                ],
            )
            .map_err(plain)?;
        }
        all.commit().map_err(plain)
    }

    /// The only place that marks an item as looked at by a person.
    pub(super) fn review_item(
        &self,
        _by: ByPerson,
        conversation: &str,
        id: &str,
        reviewed: bool,
    ) -> Result<(), String> {
        let _one = self
            .build
            .proof
            .writing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (db, account) = self.proof_db()?;
        let changed = db
            .execute(
                "UPDATE build_proof_items SET reviewed_at = ?4 WHERE account = ?1 AND conversation = ?2 AND id = ?3",
                params![account, conversation, id, reviewed.then(now)],
            )
            .map_err(plain)?;
        if changed == 0 {
            return Err("That item isn't on the checklist any more.".into());
        }
        Ok(())
    }

    /// Takes a check, a picture or an item away.
    pub(super) fn remove_proof(&self, conversation: &str, id: &str) -> Result<(), String> {
        let picture = self
            .proof_of(conversation)?
            .pictures
            .into_iter()
            .find(|picture| picture.id == id);
        let (db, account) = self.proof_db()?;
        for table in [
            "build_proof_checks",
            "build_proof_pictures",
            "build_proof_items",
        ] {
            db.execute(
                &format!(
                    "DELETE FROM {table} WHERE account = ?1 AND conversation = ?2 AND id = ?3"
                ),
                params![account, conversation, id],
            )
            .map_err(plain)?;
        }
        if let Some(picture) = picture {
            let file = self.pictures_folder(conversation)?.join(&picture.file);
            if let Err(error) = fs::remove_file(file) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    return Err(error.to_string());
                }
            }
        }
        Ok(())
    }

    /// Where a chat's pictures are kept, in Misty's own data. The names say nothing about the account or the chat.
    pub(super) fn pictures_folder(&self, conversation: &str) -> Result<PathBuf, String> {
        let account = self.account_id();
        if account.is_empty() {
            return Err("Sign in to Misty first.".into());
        }
        let mut hash = Sha256::new();
        for part in [account.as_str(), conversation] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part.as_bytes());
        }
        Ok(self
            .host_dir
            .join("build-proof")
            .join(&hex::encode(hash.finalize())[..32]))
    }
}
