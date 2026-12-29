// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! `jobs.db`: one row per job, holding its kind, label, status, priority, saved state, last
//! progress and outcome. Finished rows are kept for a week, as the history Transfers shows.
use std::{path::Path, time::Duration};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::jobs::{JobId, JobResult, Priority, Progress, Status};

const KEPT: Duration = Duration::from_secs(7 * 24 * 60 * 60);

const MIGRATIONS: &[&str] = &["CREATE TABLE jobs (
        id TEXT PRIMARY KEY,
        kind TEXT NOT NULL,
        label TEXT NOT NULL,
        status TEXT NOT NULL,
        priority INTEGER NOT NULL DEFAULT 0,
        dedup_key TEXT,
        state BLOB,
        progress TEXT,
        output TEXT,
        error TEXT,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        finished_at INTEGER
    );
    CREATE INDEX jobs_by_status ON jobs (status, priority DESC, created_at);
    CREATE INDEX jobs_by_dedup ON jobs (kind, dedup_key) WHERE dedup_key IS NOT NULL;"];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobRow {
    pub id: JobId,
    pub kind: String,
    pub label: String,
    pub status: Status,
    pub priority: Priority,
    #[serde(skip)]
    pub dedup_key: Option<String>,
    #[serde(skip)]
    pub state: Option<Vec<u8>>,
    pub progress: Option<Progress>,
    pub output: Option<serde_json::Value>,
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub finished_at: Option<i64>,
}

pub(crate) struct Store {
    db: Connection,
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn row(row: &Row<'_>) -> rusqlite::Result<JobRow> {
    let id: String = row.get("id")?;
    let status: String = row.get("status")?;
    let progress: Option<String> = row.get("progress")?;
    let output: Option<String> = row.get("output")?;
    Ok(JobRow {
        id: JobId::parse(&id).unwrap_or_default(),
        kind: row.get("kind")?,
        label: row.get("label")?,
        status: Status::from_str(&status).unwrap_or(Status::Failed),
        priority: Priority::from_rank(row.get("priority")?),
        dedup_key: row.get("dedup_key")?,
        state: row.get("state")?,
        progress: progress.and_then(|text| serde_json::from_str(&text).ok()),
        output: output.and_then(|text| serde_json::from_str(&text).ok()),
        error: row.get("error")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        finished_at: row.get("finished_at")?,
    })
}

impl Store {
    #[allow(clippy::disallowed_methods)]
    pub(crate) fn open(path: &Path) -> JobResult<Self> {
        let db = Connection::open(path)?;
        Self::with(db)
    }

    pub(crate) fn in_memory() -> JobResult<Self> {
        Self::with(Connection::open_in_memory()?)
    }

    fn with(db: Connection) -> JobResult<Self> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.busy_timeout(Duration::from_secs(5))?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            db.execute_batch(migration)?;
            db.pragma_update(None, "user_version", (index + 1) as i64)?;
        }
        Ok(Self { db })
    }

    pub(crate) fn insert(&self, job: &JobRow) -> JobResult<()> {
        self.db.execute(
            "INSERT INTO jobs (id, kind, label, status, priority, dedup_key, state, progress,
                created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![
                job.id.to_string(),
                job.kind,
                job.label,
                job.status.as_str(),
                job.priority.rank(),
                job.dedup_key,
                job.state,
                job.progress
                    .as_ref()
                    .and_then(|progress| serde_json::to_string(progress).ok()),
                job.created_at,
            ],
        )?;
        Ok(())
    }

    pub(crate) fn get(&self, id: JobId) -> JobResult<Option<JobRow>> {
        Ok(self
            .db
            .query_row(
                "SELECT * FROM jobs WHERE id = ?1",
                params![id.to_string()],
                row,
            )
            .optional()?)
    }

    pub(crate) fn live_with_key(&self, kind: &str, key: &str) -> JobResult<Option<JobId>> {
        let id: Option<String> = self
            .db
            .query_row(
                "SELECT id FROM jobs WHERE kind = ?1 AND dedup_key = ?2
                 AND status IN ('queued', 'running', 'paused') LIMIT 1",
                params![kind, key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(id.and_then(|id| JobId::parse(&id)))
    }

    pub(crate) fn set_status(&self, id: JobId, status: Status) -> JobResult<()> {
        let now = now_ms();
        let finished = status.finished().then_some(now);
        self.db.execute(
            "UPDATE jobs SET status = ?2, updated_at = ?3, finished_at = COALESCE(?4, finished_at)
             WHERE id = ?1",
            params![id.to_string(), status.as_str(), now, finished],
        )?;
        Ok(())
    }

    pub(crate) fn save_state(&self, id: JobId, state: &[u8], progress: &Progress) -> JobResult<()> {
        self.db.execute(
            "UPDATE jobs SET state = ?2, progress = ?3, updated_at = ?4 WHERE id = ?1",
            params![
                id.to_string(),
                state,
                serde_json::to_string(progress).ok(),
                now_ms()
            ],
        )?;
        Ok(())
    }

    pub(crate) fn finish(
        &self,
        id: JobId,
        status: Status,
        output: Option<&serde_json::Value>,
        error: Option<&str>,
        progress: &Progress,
    ) -> JobResult<()> {
        let now = now_ms();
        self.db.execute(
            "UPDATE jobs SET status = ?2, output = ?3, error = ?4, progress = ?5, state = NULL,
                updated_at = ?6, finished_at = ?6
             WHERE id = ?1",
            params![
                id.to_string(),
                status.as_str(),
                output.and_then(|output| serde_json::to_string(output).ok()),
                error,
                serde_json::to_string(progress).ok(),
                now
            ],
        )?;
        Ok(())
    }

    pub(crate) fn fail(&self, id: JobId, error: &str) -> JobResult<()> {
        let now = now_ms();
        self.db.execute(
            "UPDATE jobs SET status = 'failed', error = ?2, state = NULL, updated_at = ?3,
                finished_at = ?3
             WHERE id = ?1",
            params![id.to_string(), error, now],
        )?;
        Ok(())
    }

    pub(crate) fn remove(&self, id: JobId) -> JobResult<()> {
        self.db
            .execute("DELETE FROM jobs WHERE id = ?1", params![id.to_string()])?;
        Ok(())
    }

    pub(crate) fn unfinished(&self) -> JobResult<Vec<JobRow>> {
        let mut statement = self.db.prepare(
            "SELECT * FROM jobs WHERE status IN ('queued', 'running', 'paused')
             ORDER BY priority DESC, created_at",
        )?;
        let rows = statement.query_map([], row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub(crate) fn list(&self, limit: usize) -> JobResult<Vec<JobRow>> {
        let mut statement = self.db.prepare(
            "SELECT * FROM jobs
             ORDER BY CASE WHEN finished_at IS NULL THEN 0 ELSE 1 END, created_at DESC
             LIMIT ?1",
        )?;
        let rows = statement.query_map(params![limit as i64], row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub(crate) fn clear_finished(&self) -> JobResult<()> {
        self.db
            .execute("DELETE FROM jobs WHERE finished_at IS NOT NULL", [])?;
        Ok(())
    }

    pub(crate) fn prune(&self) -> JobResult<()> {
        let horizon = now_ms() - KEPT.as_millis() as i64;
        self.db.execute(
            "DELETE FROM jobs WHERE finished_at IS NOT NULL AND finished_at < ?1",
            params![horizon],
        )?;
        Ok(())
    }
}
