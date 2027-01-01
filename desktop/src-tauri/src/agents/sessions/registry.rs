//! Agent sessions and the runtimes they are bound to, saved in `misty.db`.

use std::sync::mpsc::{channel, Sender};
use std::sync::LazyLock;

use misty_core::clock::now_ms;
use misty_core::storage::store::Store;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::ipc::InvokeResolver;
use tauri::{Runtime, State};
use tokio::sync::oneshot;

use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionRecord {
    pub session_id: String,
    pub account: String,
    pub workspace_id: String,
    pub checkout_id: String,
    pub active_device_id: String,
    #[serde(default = "default_epoch")]
    pub owner_lease_epoch: i64,
    pub agent_name: String,
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_idle")]
    pub status: String,
    #[serde(default)]
    pub status_detail: String,
    #[serde(default)]
    pub linked_space_id: Option<String>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_activity_at: i64,
}

fn default_epoch() -> i64 {
    1
}

fn default_idle() -> String {
    "idle".into()
}

fn normalize_status(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "needs_you" | "needs-you" | "needs_input" | "blocked" | "approval" | "error" => "needs_you",
        "working" | "running" | "queued" | "starting" | "compacting" | "handing_off" => "working",
        _ => "idle",
    }
}

pub fn list_sessions(store: &Store, account: &str) -> Result<Vec<AgentSessionRecord>, String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT session_id, account, workspace_id, checkout_id, active_device_id,
                    owner_lease_epoch, agent_name, provider, model, status, status_detail,
                    linked_space_id, archived, created_at, last_activity_at
             FROM agent_sessions
             WHERE account = ?1 AND archived = 0
             ORDER BY last_activity_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![account], |row| {
            Ok(AgentSessionRecord {
                session_id: row.get(0)?,
                account: row.get(1)?,
                workspace_id: row.get(2)?,
                checkout_id: row.get(3)?,
                active_device_id: row.get(4)?,
                owner_lease_epoch: row.get(5)?,
                agent_name: row.get(6)?,
                provider: row.get(7)?,
                model: row.get(8)?,
                status: row.get(9)?,
                status_detail: row.get(10)?,
                linked_space_id: row.get(11)?,
                archived: row.get::<_, i64>(12)? != 0,
                created_at: row.get(13)?,
                last_activity_at: row.get(14)?,
            })
        })
        .map_err(|e| e.to_string())?;

    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

pub fn upsert_session(
    store: &Store,
    account: &str,
    session: &AgentSessionRecord,
) -> Result<(), String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let ts = now_ms();
    let status = normalize_status(&session.status);
    conn.execute(
        "INSERT INTO agent_sessions (
            session_id, account, workspace_id, checkout_id, active_device_id,
            owner_lease_epoch, agent_name, provider, model, status, status_detail,
            linked_space_id, archived, created_at, last_activity_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
         ON CONFLICT(session_id) DO UPDATE SET
            workspace_id = excluded.workspace_id,
            checkout_id = excluded.checkout_id,
            active_device_id = excluded.active_device_id,
            owner_lease_epoch = MAX(agent_sessions.owner_lease_epoch, excluded.owner_lease_epoch),
            agent_name = excluded.agent_name,
            provider = excluded.provider,
            model = excluded.model,
            status = excluded.status,
            status_detail = excluded.status_detail,
            linked_space_id = excluded.linked_space_id,
            archived = excluded.archived,
            last_activity_at = excluded.last_activity_at",
        params![
            session.session_id,
            account,
            session.workspace_id,
            session.checkout_id,
            session.active_device_id,
            session.owner_lease_epoch.max(1),
            session.agent_name,
            session.provider,
            session.model,
            status,
            session.status_detail,
            session.linked_space_id,
            if session.archived { 1 } else { 0 },
            if session.created_at > 0 {
                session.created_at
            } else {
                ts
            },
            ts,
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn update_status(
    store: &Store,
    account: &str,
    session_id: &str,
    status: &str,
    status_detail: &str,
) -> Result<(), String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let ts = now_ms();
    let norm = normalize_status(status);
    conn.execute(
        "UPDATE agent_sessions SET status = ?2, status_detail = ?3, last_activity_at = ?4
         WHERE session_id = ?1 AND account = ?5",
        params![session_id, norm, status_detail, ts, account],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn switch_device(
    store: &Store,
    account: &str,
    session_id: &str,
    target_device_id: &str,
    expected_epoch: i64,
) -> Result<(), String> {
    let conn = store.connect().map_err(|e| e.to_string())?;
    let ts = now_ms();
    let updated = conn
        .execute(
            "UPDATE agent_sessions
         SET active_device_id = ?2, owner_lease_epoch = owner_lease_epoch + 1, last_activity_at = ?3
         WHERE session_id = ?1 AND account = ?4 AND owner_lease_epoch = ?5",
            params![session_id, target_device_id, ts, account, expected_epoch],
        )
        .map_err(|e| e.to_string())?;
    if updated == 0 {
        return Err("This session is missing or already moved to another computer.".into());
    }
    Ok(())
}

/// The answer of a command whose work waits in the sessions' line. A command that isn't `async` is called on the main
/// thread in the order the window sent it, so the line keeps that order; an `async` one may be overtaken. `tauri::command`
/// asks the returned value how to answer, and this one answers when the work is done.
pub struct InLine<T>(oneshot::Receiver<Result<T, String>>);

pub struct AnswersLater;

impl<T> InLine<T> {
    pub fn blocking_kind(&self) -> AnswersLater {
        AnswersLater
    }
}

impl AnswersLater {
    pub fn block<R: Runtime, T: Serialize + Send + 'static>(
        self,
        line: InLine<T>,
        resolver: InvokeResolver<R>,
    ) {
        resolver.respond_async(async move {
            line.0
                .await
                .unwrap_or_else(|_| Err("Couldn't reach the saved chats.".into()))
                .map_err(Into::into)
        });
    }
}

/// Runs the work after everything asked before it, on a thread of its own: the database can be locked for seconds.
fn in_line<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> InLine<T> {
    type Job = Box<dyn FnOnce() + Send>;
    static LINE: LazyLock<Sender<Job>> = LazyLock::new(|| {
        let (sender, jobs) = channel::<Job>();
        let _ = std::thread::Builder::new()
            .name("misty-sessions".into())
            .spawn(move || jobs.into_iter().for_each(|job| job()));
        sender
    });
    let (answer, answered) = oneshot::channel();
    let _ = LINE.send(Box::new(move || {
        let _ = answer.send(work());
    }));
    InLine(answered)
}

#[tauri::command]
pub fn sessions_list(
    state: State<'_, MistyRuntime>,
    account: String,
) -> InLine<Vec<AgentSessionRecord>> {
    let store = state.environment.store();
    in_line(move || list_sessions(&store, &account))
}

#[tauri::command]
pub fn sessions_upsert(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    session: AgentSessionRecord,
) -> InLine<()> {
    let (allowed, store) = (person_window(&webview), state.environment.store());
    in_line(move || {
        allowed?;
        upsert_session(&store, &account, &session)
    })
}

#[tauri::command]
pub fn sessions_update_status(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    session_id: String,
    status: String,
    status_detail: String,
) -> InLine<()> {
    let (allowed, store) = (person_window(&webview), state.environment.store());
    in_line(move || {
        allowed?;
        update_status(&store, &account, &session_id, &status, &status_detail)
    })
}

#[tauri::command]
pub fn sessions_switch_device(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    session_id: String,
    target_device_id: String,
    expected_epoch: i64,
) -> InLine<()> {
    let (allowed, store) = (person_window(&webview), state.environment.store());
    in_line(move || {
        allowed?;
        switch_device(
            &store,
            &account,
            &session_id,
            &target_device_id,
            expected_epoch,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_sessions_and_enforces_lease_epoch_on_device_switch() {
        let dir = std::env::temp_dir().join(format!("misty-sessions-{}", uuid::Uuid::new_v4()));
        let store = Store::at(dir.join("misty.db"));
        let sess = AgentSessionRecord {
            session_id: "sess_1".into(),
            account: "acc_1".into(),
            workspace_id: "local-1".into(),
            checkout_id: "main".into(),
            active_device_id: "local".into(),
            owner_lease_epoch: 1,
            agent_name: "Claude".into(),
            provider: "claude".into(),
            model: "claude-opus-4-6".into(),
            status: "working".into(),
            status_detail: "Editing".into(),
            linked_space_id: None,
            archived: false,
            created_at: 100,
            last_activity_at: 100,
        };
        upsert_session(&store, "acc_1", &sess).unwrap();

        // Stale epoch must fail
        assert!(switch_device(&store, "acc_1", "sess_1", "ssh:studio", 99).is_err());
        // Valid epoch succeeds and increments lease epoch to 2
        switch_device(&store, "acc_1", "sess_1", "ssh:studio", 1).unwrap();

        let listed = list_sessions(&store, "acc_1").unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].active_device_id, "ssh:studio");
        assert_eq!(listed[0].owner_lease_epoch, 2);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
