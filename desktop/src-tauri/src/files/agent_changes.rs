//! What agents changed at a path, for the details Files shows of an item, and the person's own undo
//! of it. The rows are the ones `agent_authorize` writes for every change an agent makes.
use std::path::Path;

use rusqlite::params;
use serde::Serialize;
use misty_core::storage::store::Store;
use tauri::{AppHandle, State};

use super::files_gate;
use crate::app::runtime::MistyRuntime;

const CHANGES_MOST: usize = 50;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentChange {
    at: i64,
    agent_id: String,
    content_hash: String,
    /// What the change replaced: `version:<id>`, or an item in the Trash.
    replaced: Option<String>,
}

fn changes_at(store: &Store, path: &Path) -> Result<Vec<AgentChange>, String> {
    let connection = store.connect().map_err(|error| error.to_string())?;
    let mut statement = connection
        .prepare(
            "SELECT at, agent_id, content_hash, replaced FROM agent_file_audit
             WHERE path = ?1 AND result = 'ok' AND content_hash IS NOT NULL
             ORDER BY at DESC, id DESC
             LIMIT ?2",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(
            params![path.to_string_lossy(), CHANGES_MOST as i64],
            |row| {
                Ok(AgentChange {
                    at: row.get(0)?,
                    agent_id: row.get(1)?,
                    content_hash: row.get(2)?,
                    replaced: row.get(3)?,
                })
            },
        )
        .map_err(|error| error.to_string())?;
    rows.collect::<rusqlite::Result<_>>()
        .map_err(|error| error.to_string())
}

/// Puts back what an agent replaced, unless the item changed after the agent's last change to it.
fn undo(store: &Store, path: &Path, replaced: &str) -> Result<(), String> {
    let changes = changes_at(store, path)?;
    if !changes
        .iter()
        .any(|change| change.replaced.as_deref() == Some(replaced))
    {
        return Err("That change isn't one an agent made here.".into());
    }
    let there = files_gate::stat(path).is_ok();
    if there {
        let now = super::power::sha256_of(path, |_| true)?;
        if now.as_deref() != changes.first().map(|change| change.content_hash.as_str()) {
            return Err(
                "It has changed since the agent changed it, so Misty left it as it is.".into(),
            );
        }
    }
    if let Some(version) = replaced.strip_prefix("version:") {
        let version = version
            .parse()
            .map_err(|_| "That version isn't kept anymore.".to_string())?;
        return super::versions::restore_for_files(path, version, "person");
    }
    if !super::trash::can_put_back(replaced) {
        return Err("What the agent replaced isn't in the Trash anymore.".into());
    }
    if there {
        return super::trash::trade_back(path, replaced).map(drop);
    }
    let (result, _) = super::trash::put_back_ids(&[replaced.to_owned()]);
    match result.failed.into_iter().next() {
        Some(failure) => Err(failure.error),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn files_agent_changes(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    path: String,
) -> Result<Vec<AgentChange>, String> {
    super::person_window(&webview)?;
    let path = super::asked_path(&path)?;
    let store = state.environment.store();
    super::blocking(move || changes_at(&store, &path)).await
}

#[tauri::command]
pub async fn files_agent_change_undo(
    app: AppHandle,
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    path: String,
    replaced: String,
) -> Result<(), String> {
    super::person_window(&webview)?;
    let path = super::asked_path(&path)?;
    let store = state.environment.store();
    super::blocking(move || {
        super::trash::attach(&app);
        undo(&store, &path, &replaced)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agents_change_is_undone_only_while_the_file_is_as_it_left_it() {
        let dir = tempfile::Builder::new()
            .prefix("misty-changes-")
            .tempdir()
            .unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let store = Store::at(root.join("misty.db"));
        let path = root.join("plan.md");
        std::fs::write(&path, "first").unwrap();
        let version = super::super::versions::keep(&path, "agent").expect("a version");
        std::fs::write(&path, "agent's").unwrap();
        let hash = super::super::power::sha256_of(&path, |_| true)
            .unwrap()
            .unwrap();
        let replaced = format!("version:{version}");
        store
            .connect()
            .unwrap()
            .execute(
                "INSERT INTO agent_file_audit (at, agent_id, op, path, result, content_hash, replaced)
                 VALUES (1, 'a', 'files.edit', ?1, 'ok', ?2, ?3)",
                params![path.to_string_lossy(), hash, replaced],
            )
            .unwrap();
        assert!(undo(&store, &path, "version:0").is_err());
        std::fs::write(&path, "mine").unwrap();
        assert!(undo(&store, &path, &replaced).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
        std::fs::write(&path, "agent's").unwrap();
        undo(&store, &path, &replaced).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
    }
}
