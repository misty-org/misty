// The engine layer's tables live in Misty's own database (misty.db) with a `cli_` prefix: the
// session index of each CLI's own files, the full-text search index, plan reviews and the engine
// settings. They belong to this device and are never synced; the CLIs' own files stay the source of
// truth.

pub(crate) use misty_agents::starts::config::engine_support::db::*;

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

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
