use parking_lot::Mutex;
use rusqlite::Connection;

pub static GLOBAL: std::sync::OnceLock<std::sync::Arc<Db>> = std::sync::OnceLock::new();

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

    pub fn open_store(store: &misty_core::storage::store::Store) -> rusqlite::Result<Self> {
        let conn = store.connect()?;
        migrate(&conn)?;
        retire_unused(&conn)?;
        let reader = store.connect()?;
        reader.pragma_update(None, "query_only", true)?;
        Ok(Self(Mutex::new(conn), Mutex::new(reader)))
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn open_at(path: &std::path::Path) -> rusqlite::Result<Self> {
        Self::open_store(&misty_core::storage::store::Store::at(path))
    }
}

pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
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

pub const RETIRED_TABLES: &[&str] = &[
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
    // It opened each linked folder to every agent.
    "cli_granted_roots",
];

pub fn retire_unused(conn: &Connection) -> rusqlite::Result<()> {
    for table in RETIRED_TABLES {
        conn.execute_batch(&format!("DROP TABLE IF EXISTS {table};"))?;
    }
    Ok(())
}
