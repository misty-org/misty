use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use tauri::State;

use crate::agents::run_db;
use crate::app::error::APIResult;
use crate::app::runtime::MistyRuntime;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAgentChannel {
    pub id: String,
    pub space_id: String,
    pub category_id: Option<String>,
    pub title: String,
    pub engine_id: String,
    pub position: i64,
    pub created_at: String,
    pub threads: Vec<LocalAgentThread>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAgentThread {
    pub id: String,
    pub title: String,
    pub working_dir: String,
    pub engine_id: String,
    pub engine_session_id: Option<String>,
    pub main: bool,
    pub created_at: String,
    pub folder_exists: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAgentMessage {
    pub id: String,
    pub seq: i64,
    pub kind: String,
    pub content_json: String,
    pub created_at: String,
}

fn has_local_channels(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'local_agent_channels'",
        [],
        |_| Ok(()),
    )
    .optional()
    .map(|found| found.is_some())
}

fn has_table(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
        params![name],
        |_| Ok(()),
    )
    .optional()
    .map(|found| found.is_some())
}

fn belongs_to(conn: &Connection, agent_id: &str, account: &str) -> rusqlite::Result<bool> {
    if !has_table(conn, "agent_chats")? {
        return Ok(true);
    }
    let mut stmt =
        conn.prepare("SELECT account FROM agent_chats WHERE kind = 'agent' AND id = ?1")?;
    let owners = stmt
        .query_map(params![agent_id], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if !owners.is_empty() {
        return Ok(owners.iter().any(|owner| owner == account));
    }
    let others: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM agent_chats WHERE account <> ?1)",
        params![account],
        |row| row.get(0),
    )?;
    Ok(!others)
}

fn load_threads(conn: &Connection, channel_id: &str) -> rusqlite::Result<Vec<LocalAgentThread>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, working_dir, engine_id, engine_session_id, main, created_at
         FROM local_agent_threads WHERE channel_id = ?1 ORDER BY main DESC, created_at ASC",
    )?;
    let rows = stmt.query_map(params![channel_id], |row| {
        let working_dir: String = row.get(2)?;
        let folder_exists = !working_dir.is_empty() && std::path::Path::new(&working_dir).is_dir();
        Ok(LocalAgentThread {
            id: row.get(0)?,
            title: row.get(1)?,
            working_dir,
            engine_id: row.get(3)?,
            engine_session_id: row.get(4)?,
            main: row.get::<_, i64>(5)? != 0,
            created_at: row.get(6)?,
            folder_exists,
        })
    })?;
    rows.collect()
}

#[tauri::command]
pub async fn local_agent_channels_spaces(state: State<'_, MistyRuntime>) -> APIResult<Vec<String>> {
    run_db(state.agents.database_path.clone(), |conn| {
        if !has_local_channels(conn)? {
            return Ok(Vec::new());
        }
        let mut stmt =
            conn.prepare("SELECT DISTINCT space_id FROM local_agent_channels ORDER BY space_id")?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        rows.collect()
    })
    .await
}

fn list_channels(
    conn: &Connection,
    space_id: &str,
    account: &str,
) -> rusqlite::Result<Vec<LocalAgentChannel>> {
    if !has_local_channels(conn)? {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        "SELECT id, space_id, category_id, title, engine_id, position, created_at, agent_id
         FROM local_agent_channels WHERE space_id = ?1 ORDER BY position ASC, created_at ASC",
    )?;
    let rows = stmt.query_map(params![space_id], |row| {
        Ok((
            LocalAgentChannel {
                id: row.get(0)?,
                space_id: row.get(1)?,
                category_id: row.get(2)?,
                title: row.get(3)?,
                engine_id: row.get(4)?,
                position: row.get(5)?,
                created_at: row.get(6)?,
                threads: Vec::new(),
            },
            row.get::<_, String>(7)?,
        ))
    })?;
    let mut out = Vec::new();
    for item in rows {
        let (mut channel, agent_id) = item?;
        if !belongs_to(conn, &agent_id, account)? {
            continue;
        }
        channel.threads = load_threads(conn, &channel.id)?;
        out.push(channel);
    }
    Ok(out)
}

#[tauri::command]
pub async fn local_agent_channels_list(
    space_id: String,
    account: String,
    state: State<'_, MistyRuntime>,
) -> APIResult<Vec<LocalAgentChannel>> {
    run_db(state.agents.database_path.clone(), move |conn| {
        list_channels(conn, &space_id, &account)
    })
    .await
}

#[tauri::command]
pub async fn local_agent_thread_messages(
    thread_id: String,
    state: State<'_, MistyRuntime>,
) -> APIResult<Vec<LocalAgentMessage>> {
    run_db(state.agents.database_path.clone(), move |conn| {
        if !has_local_channels(conn)? {
            return Ok(Vec::new());
        }
        let mut stmt = conn.prepare(
            "SELECT id, seq, kind, content_json, created_at
             FROM local_agent_messages WHERE thread_id = ?1 ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map(params![thread_id], |row| {
            Ok(LocalAgentMessage {
                id: row.get(0)?,
                seq: row.get(1)?,
                kind: row.get(2)?,
                content_json: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;
        rows.collect()
    })
    .await
}

fn forget_channel(conn: &mut Connection, channel_id: &str) -> rusqlite::Result<()> {
    if !has_local_channels(conn)? {
        return Ok(());
    }
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM local_agent_messages WHERE thread_id IN (SELECT id FROM local_agent_threads WHERE channel_id = ?1)",
        params![channel_id],
    )?;
    tx.execute(
        "DELETE FROM local_agent_threads WHERE channel_id = ?1",
        params![channel_id],
    )?;
    tx.execute(
        "DELETE FROM local_agent_channels WHERE id = ?1",
        params![channel_id],
    )?;
    let left: i64 = tx.query_row("SELECT COUNT(*) FROM local_agent_channels", [], |row| {
        row.get(0)
    })?;
    if left == 0 {
        tx.execute_batch(
            "DROP TABLE IF EXISTS local_agent_messages;
             DROP TABLE IF EXISTS local_agent_threads;
             DROP TABLE IF EXISTS local_agent_channels;",
        )?;
    }
    tx.commit()
}

#[tauri::command]
pub async fn local_agent_channel_forget(
    channel_id: String,
    state: State<'_, MistyRuntime>,
) -> APIResult<()> {
    run_db(state.agents.database_path.clone(), move |conn| {
        forget_channel(conn, &channel_id)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE local_agent_channels (id TEXT PRIMARY KEY, space_id TEXT NOT NULL, category_id TEXT,
                title TEXT NOT NULL, agent_id TEXT NOT NULL, engine_id TEXT NOT NULL, position INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
             CREATE TABLE local_agent_threads (id TEXT PRIMARY KEY, space_id TEXT NOT NULL, channel_id TEXT NOT NULL,
                title TEXT NOT NULL, working_dir TEXT NOT NULL DEFAULT '', engine_id TEXT NOT NULL, engine_session_id TEXT,
                imported_from TEXT, main INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
             CREATE TABLE local_agent_messages (id TEXT PRIMARY KEY, thread_id TEXT NOT NULL, seq INTEGER NOT NULL,
                kind TEXT NOT NULL, content_json TEXT NOT NULL, created_at TEXT NOT NULL);
             INSERT INTO local_agent_channels VALUES ('a','s',NULL,'A','x','claude',0,'t','t'),('b','s',NULL,'B','y','codex',1,'t','t');
             INSERT INTO local_agent_threads VALUES ('ta','s','a','A','','claude',NULL,NULL,1,'t','t'),('tb','s','b','B','','codex',NULL,NULL,1,'t','t');
             INSERT INTO local_agent_messages VALUES ('m1','ta',1,'person','{}','t'),('m2','tb',1,'person','{}','t');",
        )
        .unwrap();
        conn
    }

    #[test]
    fn forgetting_a_channel_keeps_the_others_and_drops_the_tables_with_the_last() {
        let mut conn = seeded();
        forget_channel(&mut conn, "a").unwrap();
        let messages: i64 = conn
            .query_row("SELECT COUNT(*) FROM local_agent_messages", [], |row| row.get(0))
            .unwrap();
        assert_eq!(messages, 1);
        assert_eq!(load_threads(&conn, "b").unwrap().len(), 1);
        forget_channel(&mut conn, "b").unwrap();
        assert!(!has_local_channels(&conn).unwrap());
        forget_channel(&mut conn, "b").unwrap();
    }

    #[test]
    fn only_the_account_that_keeps_a_channels_agent_lists_it() {
        let conn = seeded();
        assert_eq!(list_channels(&conn, "s", "me").unwrap().len(), 2);
        conn.execute_batch(
            "CREATE TABLE agent_chats (account TEXT NOT NULL, kind TEXT NOT NULL, id TEXT NOT NULL,
                document TEXT NOT NULL, updated_at INTEGER NOT NULL, PRIMARY KEY (account, kind, id));
             INSERT INTO agent_chats VALUES ('me','agent','x','{}',0);",
        )
        .unwrap();
        let mine: Vec<String> = list_channels(&conn, "s", "me")
            .unwrap()
            .into_iter()
            .map(|channel| channel.id)
            .collect();
        assert_eq!(mine, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(
            list_channels(&conn, "s", "someone")
                .unwrap()
                .into_iter()
                .map(|channel| channel.id)
                .collect::<Vec<_>>(),
            Vec::<String>::new()
        );
        conn.execute_batch("INSERT INTO agent_chats VALUES ('someone','agent','y','{}',0);")
            .unwrap();
        let mine: Vec<String> = list_channels(&conn, "s", "me")
            .unwrap()
            .into_iter()
            .map(|channel| channel.id)
            .collect();
        assert_eq!(mine, vec!["a".to_string()]);
        let theirs = list_channels(&conn, "s", "someone").unwrap();
        assert_eq!(theirs.len(), 1);
        assert_eq!(theirs[0].id, "b");
        assert!(!theirs[0].threads[0].folder_exists);
    }
}
