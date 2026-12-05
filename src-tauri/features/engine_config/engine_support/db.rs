// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// src-tauri/src/db.rs. The engine layer's tables live in Misty's own database (misty.db) with a
// `cli_` prefix: the session index of each CLI's own files, the full-text search index, plan
// reviews and the engine settings. They belong to this device and are never synced; the CLIs' own files stay the
// source of truth.

use parking_lot::Mutex;
use rusqlite::Connection;

pub const CACHE_VERSION: &str = "3";

static GLOBAL: std::sync::OnceLock<std::sync::Arc<Db>> = std::sync::OnceLock::new();

pub fn global() -> Option<&'static std::sync::Arc<Db>> {
    GLOBAL.get()
}

pub fn set_global(db: std::sync::Arc<Db>) {
    let _ = GLOBAL.set(db);
}

pub struct Db(pub Mutex<Connection>, Mutex<Connection>);

impl Db {
    pub fn read(&self) -> parking_lot::MutexGuard<'_, Connection> {
        self.1.lock()
    }

    pub fn wal_checkpoint_passive(&self) -> Result<(i64, i64), String> {
        let conn = self.0.lock();
        conn.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| {
            Ok((r.get(1)?, r.get(2)?))
        })
        .map_err(|e| e.to_string())
    }

    pub fn open_store(store: &database::store::Store) -> rusqlite::Result<Self> {
        let conn = store.connect()?;
        migrate(&conn)?;
        retire_unused(&conn)?;
        let reader = store.connect()?;
        reader.pragma_update(None, "query_only", true)?;
        Ok(Self(Mutex::new(conn), Mutex::new(reader)))
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn open_at(path: &std::path::Path) -> rusqlite::Result<Self> {
        Self::open_store(&database::store::Store::at(path))
    }

    pub fn granted_roots(&self) -> Result<Vec<String>, String> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT path FROM cli_granted_roots ORDER BY granted_at")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            match row {
                Ok(path) => out.push(path),
                Err(e) => eprintln!("[db] skipping undecodable cli_granted_roots row: {e}"),
            }
        }
        Ok(out)
    }

    pub fn add_granted_root(&self, path: &str) -> Result<(), String> {
        let conn = self.0.lock();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        conn.execute(
            "INSERT OR IGNORE INTO cli_granted_roots(path, granted_at) VALUES(?1, ?2)",
            rusqlite::params![path, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS cli_settings(
            id INTEGER PRIMARY KEY CHECK (id = 1),
            document TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS cli_signed_in_here(
            engine TEXT PRIMARY KEY
        );
        CREATE TABLE IF NOT EXISTS cli_meta(
            key TEXT PRIMARY KEY,
            value TEXT
        );
        CREATE TABLE IF NOT EXISTS cli_granted_roots(
            path TEXT PRIMARY KEY,
            granted_at INTEGER NOT NULL
        );
        -- The source of truth for plan reviews (engine/plan_review.rs).
        CREATE TABLE IF NOT EXISTS cli_plan_reviews(
            plan_id TEXT NOT NULL,
            engine TEXT NOT NULL,
            session_id TEXT NOT NULL,
            workspace_path TEXT NOT NULL,
            run_id TEXT,
            revision INTEGER NOT NULL,
            title TEXT NOT NULL DEFAULT '',
            content TEXT NOT NULL,
            content_hash TEXT NOT NULL,
            complete INTEGER NOT NULL DEFAULT 0,
            review_kind TEXT NOT NULL,
            native_plan_id TEXT,
            exec_permission TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL,
            execution TEXT NOT NULL DEFAULT 'not_started',
            decision TEXT,
            decision_intent_at INTEGER,
            applied_at INTEGER,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL,
            superseded_by INTEGER,
            PRIMARY KEY(plan_id, revision)
        );
        CREATE INDEX IF NOT EXISTS idx_cli_plan_reviews_session
            ON cli_plan_reviews(engine, session_id);
        ",
    )
}

const RETIRED_TABLES: &[&str] = &[
    "cli_session_models",
    "cli_session_efforts",
    "cli_session_providers",
    "cli_session_archives",
    "cli_accepted_internal_frames",
    "cli_messages_fts",
    "cli_fts_state",
    "cli_session_messages",
    "cli_sessions",
    "cli_workspaces",
];

fn retire_unused(conn: &Connection) -> rusqlite::Result<()> {
    for table in RETIRED_TABLES {
        conn.execute_batch(&format!("DROP TABLE IF EXISTS {table};"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_database_loses_the_retired_tables() {
        let dir = std::env::temp_dir().join(format!("misty-engine-db-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("misty.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE cli_workspaces(id TEXT PRIMARY KEY, path TEXT UNIQUE NOT NULL,
                    name TEXT NOT NULL, last_opened_at INTEGER, sort_order INTEGER,
                    pinned INTEGER NOT NULL DEFAULT 0, group_id TEXT, meta TEXT, kind TEXT,
                    parent_id TEXT);
                 INSERT INTO cli_workspaces(id, path, name, meta) VALUES('w', '/ws', 'ws', '{}');
                 CREATE TABLE cli_session_archives(engine TEXT, session_id TEXT,
                    workspace_path TEXT);
                 CREATE INDEX idx_cli_session_archives_workspace
                    ON cli_session_archives(workspace_path);
                 CREATE TABLE cli_accepted_internal_frames(engine TEXT, session_id TEXT,
                    frame_hash TEXT);",
            )
            .unwrap();
        }
        let db = Db::open_at(&path).unwrap();
        let conn = db.0.lock();
        let count = |sql: &str| -> i64 { conn.query_row(sql, [], |row| row.get(0)).unwrap() };
        for table in RETIRED_TABLES {
            assert_eq!(
                count(&format!(
                    "SELECT COUNT(*) FROM sqlite_master WHERE name = '{table}'"
                )),
                0,
                "{table}"
            );
        }
        drop(conn);
        drop(db);
        Db::open_at(&path).unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }
}
