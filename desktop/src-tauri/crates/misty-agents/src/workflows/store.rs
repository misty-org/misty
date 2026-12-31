//! Where workflows are kept: one database and one folder for their files, on this computer only.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Older runs go once a workflow has this many.
const KEPT_RUNS: i64 = 500;

pub(crate) struct Store {
    connection: Mutex<Connection>,
    pub(crate) files: PathBuf,
}

pub(crate) type Done<T> = Result<T, String>;

pub(crate) fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64)
}

pub(crate) fn new_id() -> String {
    let mut bytes = [0u8; 12];
    if getrandom::fill(&mut bytes).is_err() {
        bytes[..8].copy_from_slice(&now().to_le_bytes());
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn parsed(body: &str) -> Value {
    serde_json::from_str(body).unwrap_or(Value::Null)
}

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA secure_delete = ON;
CREATE TABLE IF NOT EXISTS folders (id TEXT PRIMARY KEY, name TEXT NOT NULL, position REAL NOT NULL);
CREATE TABLE IF NOT EXISTS workflows (
    id TEXT PRIMARY KEY, folder_id TEXT REFERENCES folders(id) ON DELETE SET NULL, name TEXT NOT NULL,
    body TEXT NOT NULL, live INTEGER, position REAL NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS versions (
    workflow_id TEXT NOT NULL REFERENCES workflows(id) ON DELETE CASCADE, number INTEGER NOT NULL, name TEXT NOT NULL,
    body TEXT NOT NULL, created_at INTEGER NOT NULL, PRIMARY KEY (workflow_id, number));
CREATE TABLE IF NOT EXISTS due (
    workflow_id TEXT NOT NULL REFERENCES workflows(id) ON DELETE CASCADE, block_id TEXT NOT NULL, cron TEXT NOT NULL,
    timezone TEXT NOT NULL, next_at INTEGER NOT NULL, PRIMARY KEY (workflow_id, block_id));
CREATE TABLE IF NOT EXISTS runs (
    id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, workflow_name TEXT NOT NULL, version INTEGER, body TEXT NOT NULL,
    trigger TEXT NOT NULL, from_block TEXT, conversation TEXT, status TEXT NOT NULL, input TEXT NOT NULL, output TEXT,
    error TEXT, started_at INTEGER NOT NULL, ended_at INTEGER);
CREATE INDEX IF NOT EXISTS runs_by_workflow ON runs (workflow_id, started_at);
CREATE INDEX IF NOT EXISTS runs_by_time ON runs (started_at);
CREATE TABLE IF NOT EXISTS steps (
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE, key TEXT NOT NULL, position INTEGER NOT NULL,
    body TEXT NOT NULL, PRIMARY KEY (run_id, key));
CREATE TABLE IF NOT EXISTS waits (
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE, key TEXT NOT NULL, until INTEGER, question TEXT,
    PRIMARY KEY (run_id, key));
CREATE TABLE IF NOT EXISTS secrets (
    name TEXT PRIMARY KEY,
    created_at INTEGER NOT NULL,
    allowed_domains TEXT NOT NULL DEFAULT '[]'
);
CREATE TABLE IF NOT EXISTS accounts (
    id TEXT PRIMARY KEY, service TEXT NOT NULL, name TEXT NOT NULL, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS tables (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, columns TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS table_rows (
    id TEXT PRIMARY KEY, table_id TEXT NOT NULL REFERENCES tables(id) ON DELETE CASCADE, position INTEGER NOT NULL,
    body TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS rows_by_table ON table_rows (table_id, position);
CREATE TABLE IF NOT EXISTS bases (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS documents (
    id TEXT PRIMARY KEY, base_id TEXT NOT NULL REFERENCES bases(id) ON DELETE CASCADE, name TEXT NOT NULL,
    size INTEGER NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL);
CREATE VIRTUAL TABLE IF NOT EXISTS passages USING fts5(
    content, base_id UNINDEXED, document_id UNINDEXED, part UNINDEXED, tokenize = 'porter unicode61');
CREATE TABLE IF NOT EXISTS files (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, size INTEGER NOT NULL, created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS messages (
    conversation TEXT NOT NULL, position INTEGER NOT NULL, role TEXT NOT NULL, content TEXT NOT NULL, at INTEGER NOT NULL,
    PRIMARY KEY (conversation, position));
";

impl Store {
    pub(crate) fn open(folder: &Path) -> Done<Self> {
        let files = folder.join("files");
        std::fs::create_dir_all(&files).map_err(text)?;
        let path = folder.join("workflows.db");
        let connection = Connection::open(&path).map_err(text)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700));
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        connection
            .busy_timeout(std::time::Duration::from_secs(5))
            .map_err(text)?;
        connection.execute_batch(SCHEMA).map_err(text)?;
        connection
            .execute_batch(crate::workflows::triggers::SCHEMA)
            .map_err(text)?;
        // Safe migration for existing databases created before `allowed_domains`.
        let _ = connection.execute(
            "ALTER TABLE secrets ADD COLUMN allowed_domains TEXT NOT NULL DEFAULT '[]'",
            [],
        );
        // The same for ones from before other things than a schedule could start a workflow.
        for column in [
            "ALTER TABLE workflows ADD COLUMN paused INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE workflows ADD COLUMN schedule_failures INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE runs ADD COLUMN depth INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE runs ADD COLUMN outside INTEGER NOT NULL DEFAULT 0",
        ] {
            let _ = connection.execute(column, []);
        }
        let store = Self {
            connection: Mutex::new(connection),
            files,
        };
        store.forget_runs()?;
        Ok(store)
    }

    /// The runs of a workflow go when it is deleted.
    pub(crate) fn forget_runs(&self) -> Done<()> {
        self.run(
            "DELETE FROM runs WHERE workflow_id NOT IN (SELECT id FROM workflows)",
            [],
        )
        .map(drop)
    }

    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn rows<T>(
        &self,
        sql: &str,
        with: impl rusqlite::Params,
        each: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    ) -> Done<Vec<T>> {
        let db = self.db();
        let mut statement = db.prepare_cached(sql).map_err(text)?;
        let rows = statement.query_map(with, each).map_err(text)?;
        rows.collect::<Result<_, _>>().map_err(text)
    }

    pub(crate) fn run(&self, sql: &str, with: impl rusqlite::Params) -> Done<usize> {
        self.db().execute(sql, with).map_err(text)
    }

    // Workflows and folders

    pub(crate) fn overview(&self) -> Done<Value> {
        let folders = self.rows(
            "SELECT id, name FROM folders ORDER BY position, name",
            [],
            |row| Ok(json!({"id": row.get::<_, String>(0)?, "name": row.get::<_, String>(1)?})),
        )?;
        let workflows = self.rows(
            "SELECT id, folder_id, name, live, updated_at, json_extract(body, '$.description'),
                    (SELECT max(number) FROM versions WHERE workflow_id = workflows.id),
                    (SELECT min(next_at) FROM due WHERE workflow_id = workflows.id), paused,
                    (SELECT json_group_array(kind) FROM triggers WHERE workflow_id = workflows.id),
                    (SELECT max(error) FROM triggers WHERE workflow_id = workflows.id)
             FROM workflows ORDER BY position, created_at",
            [],
            |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "folderId": row.get::<_, Option<String>>(1)?,
                    "name": row.get::<_, String>(2)?,
                    "live": row.get::<_, Option<i64>>(3)?,
                    "updatedAt": row.get::<_, i64>(4)?,
                    "description": row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    "newest": row.get::<_, Option<i64>>(6)?,
                    "nextRunAt": row.get::<_, Option<i64>>(7)?,
                    "paused": row.get::<_, bool>(8)?,
                    "listens": parsed(&row.get::<_, String>(9)?),
                    "trouble": row.get::<_, Option<String>>(10)?,
                }))
            },
        )?;
        Ok(json!({ "folders": folders, "workflows": workflows }))
    }

    pub(crate) fn workflow(&self, id: &str) -> Done<Value> {
        let found = self
            .db()
            .query_row(
                "SELECT body, folder_id, name FROM workflows WHERE id = ?1",
                [id],
                |row| {
                    let mut body = parsed(&row.get::<_, String>(0)?);
                    body["folderId"] = json!(row.get::<_, Option<String>>(1)?);
                    body["name"] = json!(row.get::<_, String>(2)?);
                    Ok(body)
                },
            )
            .optional()
            .map_err(text)?;
        found.ok_or_else(|| "That workflow is gone.".into())
    }

    /// Saves it whole. `was` is the time of the copy it was made from, so an older window can't undo a newer change.
    pub(crate) fn save(&self, workflow: &Value, was: Option<i64>) -> Done<Value> {
        let id = workflow["id"].as_str().ok_or("It has no ID.")?;
        let name = workflow["name"].as_str().unwrap_or("Workflow").trim();
        let mut body = workflow.clone();
        let db = self.db();
        let kept: Option<(i64, i64)> = db
            .query_row(
                "SELECT updated_at, created_at FROM workflows WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(text)?;
        let at = match kept {
            Some((updated, _)) if was.is_some_and(|was| was != updated) => {
                return Err("It was changed in another window.".into())
            }
            // Two saves in one millisecond still have different times.
            Some((updated, _)) => now().max(updated + 1),
            None => now(),
        };
        body["updatedAt"] = json!(at);
        body["createdAt"] = json!(kept.map_or(at, |(_, created)| created));
        let folder = workflow["folderId"].as_str();
        db.execute(
            "INSERT INTO workflows (id, folder_id, name, body, position, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?5)
             ON CONFLICT (id) DO UPDATE SET folder_id = ?2, name = ?3, body = ?4, updated_at = ?5",
            params![id, folder, name, body.to_string(), at],
        )
        .map_err(text)?;
        Ok(body)
    }

    pub(crate) fn place(&self, id: &str, folder: Option<&str>, position: Option<f64>) -> Done<()> {
        self.run(
            "UPDATE workflows SET folder_id = ?2, position = coalesce(?3, position) WHERE id = ?1",
            params![id, folder, position],
        )
        .map(drop)
    }

    // Versions

    pub(crate) fn versions(&self, id: &str) -> Done<Value> {
        let rows = self.rows(
            "SELECT number, versions.name, versions.created_at, number = live FROM versions
             JOIN workflows ON workflows.id = workflow_id WHERE workflow_id = ?1 ORDER BY number DESC",
            [id],
            |row| {
                Ok(json!({
                    "number": row.get::<_, i64>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "createdAt": row.get::<_, i64>(2)?,
                    "live": row.get::<_, Option<bool>>(3)?.unwrap_or(false),
                }))
            },
        )?;
        Ok(json!(rows))
    }

    pub(crate) fn version(&self, id: &str, number: i64) -> Done<Value> {
        self.db()
            .query_row(
                "SELECT body FROM versions WHERE workflow_id = ?1 AND number = ?2",
                params![id, number],
                |row| Ok(parsed(&row.get::<_, String>(0)?)),
            )
            .map_err(|_| "That version is gone.".into())
    }

    pub(crate) fn add_version(&self, id: &str, body: &Value) -> Done<i64> {
        let db = self.db();
        let number: i64 = db
            .query_row(
                "SELECT coalesce(max(number), 0) + 1 FROM versions WHERE workflow_id = ?1",
                [id],
                |row| row.get(0),
            )
            .map_err(text)?;
        db.execute(
            "INSERT INTO versions (workflow_id, number, name, body, created_at) VALUES (?1, ?2, '', ?3, ?4)",
            params![id, number, body.to_string(), now()],
        )
        .map_err(text)?;
        Ok(number)
    }

    pub(crate) fn live(&self, id: &str) -> Done<Option<i64>> {
        self.db()
            .query_row("SELECT live FROM workflows WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map(Option::flatten)
            .map_err(text)
    }

    pub(crate) fn paused(&self, id: &str) -> Done<bool> {
        let found = self.rows(
            "SELECT 1 FROM workflows WHERE id = ?1 AND paused = 1",
            [id],
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    /// Updates consecutive scheduled-run failure count and returns `(failures, workflow_name)`.
    pub(crate) fn record_schedule_outcome(&self, id: &str, failed: bool) -> Done<(i64, String)> {
        if failed {
            self.run(
                "UPDATE workflows SET schedule_failures = schedule_failures + 1 WHERE id = ?1",
                [id],
            )?;
        } else {
            self.run(
                "UPDATE workflows SET schedule_failures = 0 WHERE id = ?1",
                [id],
            )?;
        }
        self.db()
            .query_row(
                "SELECT schedule_failures, name FROM workflows WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(text)
            .map(|row| row.unwrap_or((0, String::new())))
    }

    // Runs

    /// Whether the run before this one that also started by itself failed.
    pub(crate) fn failed_before(&self, workflow: &str, run: &str) -> Done<bool> {
        self.db()
            .query_row(
                "SELECT status FROM runs WHERE workflow_id = ?1 AND id <> ?2 AND ended_at IS NOT NULL
                   AND trigger NOT IN ('manual', 'chat', 'workflow')
                 ORDER BY started_at DESC LIMIT 1",
                [workflow, run],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(text)
            .map(|status| status.as_deref() == Some("failed"))
    }

    pub(crate) fn add_run(&self, run: &NewRun<'_>) -> Done<()> {
        self.run(
            "INSERT INTO runs (id, workflow_id, workflow_name, version, body, trigger, from_block, conversation, status,
                               input, started_at, depth, outside)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'running', ?9, ?10, ?11, ?12)",
            params![
                run.id,
                run.workflow["id"].as_str(),
                run.workflow["name"].as_str().unwrap_or_default(),
                run.version,
                run.workflow.to_string(),
                run.trigger,
                run.from,
                run.conversation,
                run.input.to_string(),
                now(),
                run.depth,
                run.outside,
            ],
        )?;
        self.run(
            "DELETE FROM runs WHERE workflow_id = ?1 AND ended_at IS NOT NULL AND id NOT IN
                (SELECT id FROM runs WHERE workflow_id = ?1 ORDER BY started_at DESC LIMIT ?2)",
            params![run.workflow["id"].as_str(), KEPT_RUNS],
        )
        .map(drop)
    }

    pub(crate) fn runs(&self, asked: &Value) -> Done<Value> {
        let search = asked["search"].as_str().unwrap_or_default().trim();
        let rows = self.rows(
            &format!("{RUN_ROW} WHERE (?1 IS NULL OR workflow_id = ?1) AND (?2 IS NULL OR status = ?2)
               AND (?3 IS NULL OR trigger = ?3) AND (?4 IS NULL OR started_at >= ?4)
               AND (?5 IS NULL OR started_at < ?5)
               AND (?6 = '' OR workflow_name LIKE '%' || ?6 || '%' OR error LIKE '%' || ?6 || '%' OR id = ?6)
             ORDER BY started_at DESC LIMIT ?7"),
            params![
                asked["workflow"].as_str(),
                asked["status"].as_str(),
                asked["trigger"].as_str(),
                asked["after"].as_i64(),
                asked["before"].as_i64(),
                search,
                asked["limit"].as_i64().unwrap_or(100).clamp(1, 1000),
            ],
            run_row,
        )?;
        Ok(json!(rows))
    }

    pub(crate) fn run_row(&self, id: &str) -> Done<Value> {
        self.db()
            .query_row(&format!("{RUN_ROW} WHERE id = ?1"), [id], run_row)
            .map_err(|_| "That run is gone.".into())
    }

    pub(crate) fn run_details(&self, id: &str) -> Done<Value> {
        let mut run = self.run_row(id)?;
        let (input, output, body): (String, Option<String>, String) = self
            .db()
            .query_row(
                "SELECT input, output, body FROM runs WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(text)?;
        run["input"] = parsed(&input);
        run["output"] = output.map_or(Value::Null, |output| parsed(&output));
        run["snapshot"] = parsed(&body);
        run["steps"] = json!(self.steps(id)?);
        run["questions"] = json!(self.questions(id)?);
        Ok(run)
    }

    pub(crate) fn steps(&self, run: &str) -> Done<Vec<Value>> {
        self.rows(
            "SELECT body FROM steps WHERE run_id = ?1 ORDER BY position",
            [run],
            |row| Ok(parsed(&row.get::<_, String>(0)?)),
        )
    }

    pub(crate) fn questions(&self, run: &str) -> Done<Vec<Value>> {
        self.rows(
            "SELECT key, question FROM waits WHERE run_id = ?1 AND question IS NOT NULL",
            [run],
            |row| {
                let mut question = parsed(&row.get::<_, String>(1)?);
                question["key"] = json!(row.get::<_, String>(0)?);
                Ok(question)
            },
        )
    }

    pub(crate) fn save_step(&self, run: &str, step: &Value) -> Done<()> {
        self.run(
            "INSERT INTO steps (run_id, key, position, body)
             VALUES (?1, ?2, (SELECT coalesce(max(position), 0) + 1 FROM steps WHERE run_id = ?1), ?3)
             ON CONFLICT (run_id, key) DO UPDATE SET body = ?3",
            params![run, step["key"].as_str(), step.to_string()],
        )
        .map(drop)
    }

    /// What the blocks of a run answered, for going on with it.
    pub(crate) fn journal(&self, run: &str) -> Done<Value> {
        let mut journal = serde_json::Map::new();
        for step in self.steps(run)? {
            let output = &step["output"];
            if let (Some(key), false) = (step["key"].as_str(), output.is_null()) {
                journal.insert(key.to_owned(), output.clone());
            }
        }
        Ok(Value::Object(journal))
    }

    pub(crate) fn set_status(&self, run: &str, status: &str) -> Done<()> {
        self.run(
            "UPDATE runs SET status = ?2 WHERE id = ?1 AND ended_at IS NULL",
            params![run, status],
        )
        .map(drop)
    }

    pub(crate) fn end_run(
        &self,
        run: &str,
        status: &str,
        output: &Value,
        error: Option<&str>,
    ) -> Done<()> {
        for mut step in self.steps(run)? {
            if matches!(step["status"].as_str(), Some("running" | "waiting")) {
                step["status"] = json!("skipped");
                step["endedAt"] = json!(now());
                self.save_step(run, &step)?;
            }
        }
        self.run("DELETE FROM waits WHERE run_id = ?1", [run])?;
        self.run(
            "UPDATE runs SET status = ?2, output = ?3, error = ?4, ended_at = ?5 WHERE id = ?1",
            params![
                run,
                status,
                (!output.is_null()).then(|| output.to_string()),
                error,
                now()
            ],
        )
        .map(drop)
    }
}

pub(crate) struct NewRun<'a> {
    pub id: &'a str,
    pub workflow: &'a Value,
    pub version: Option<i64>,
    pub trigger: &'a str,
    pub from: Option<&'a str>,
    pub conversation: Option<&'a str>,
    pub input: &'a Value,
    pub depth: i64,
    pub outside: bool,
}

const RUN_ROW: &str =
    "SELECT id, workflow_id, workflow_name, version, trigger, status, error, started_at, ended_at, conversation,
            (SELECT json_group_array(event_chats.id) FROM event_chats WHERE run_id = runs.id AND started = 1),
            (SELECT count(*) FROM waits WHERE run_id = runs.id AND question IS NOT NULL),
            (SELECT title FROM events WHERE run_id = runs.id)
     FROM runs";

fn run_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": row.get::<_, String>(0)?,
        "workflowId": row.get::<_, String>(1)?,
        "workflowName": row.get::<_, String>(2)?,
        "version": row.get::<_, Option<i64>>(3)?,
        "trigger": row.get::<_, String>(4)?,
        "status": row.get::<_, String>(5)?,
        "error": row.get::<_, Option<String>>(6)?,
        "startedAt": row.get::<_, i64>(7)?,
        "endedAt": row.get::<_, Option<i64>>(8)?,
        "conversation": row.get::<_, Option<String>>(9)?,
        "chats": parsed(&row.get::<_, String>(10)?),
        "asks": row.get::<_, i64>(11)?,
        "event": row.get::<_, Option<String>>(12)?,
    }))
}
