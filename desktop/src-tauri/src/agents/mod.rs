use misty_core::files::fs;
pub mod chat_role_change;
pub mod chats;
pub mod comm_events;
pub mod commands;
pub mod file_grants;
pub mod lent_changes;
pub mod misty_command;
pub mod model_guide;
pub mod project_discovery;
pub mod recent_folders;
pub mod session_import;
pub mod shared_folders;

use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::app::error::{APIError, APIResult};
pub(crate) use chats::storage::device_id;
use chats::storage::device_snapshot_sync;
use misty_core::storage::environment::AppEnvironmentService;
use misty_core::storage::store::Store;

pub(crate) fn canonical(path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    fs::canonicalize(path).map(|path| shared_folders::plain_path(&path))
}

#[derive(Clone)]
pub struct AgentService {
    pub(crate) database_path: PathBuf,
}

impl AgentService {
    pub fn new(environment: AppEnvironmentService) -> Self {
        Self {
            database_path: environment.store().path().to_path_buf(),
        }
    }

    pub async fn device_snapshot(&self) -> APIResult<Value> {
        run_db(self.database_path.clone(), device_snapshot_sync).await
    }

    pub async fn share_folder(&self, path: PathBuf, protected: &[PathBuf]) -> APIResult<Value> {
        let chosen = misty_core::files::looks::chosen_folder(&path)
            .map_err(|error| APIError::Message(format!("Could not open that folder: {error}")))?;
        let root = shared_folders::plain_path(&chosen.real);
        if !chosen.is_folder {
            return Err(APIError::Message("Choose a folder, not a file.".into()));
        }
        shared_folders::check_root(&root, protected, dirs::home_dir().as_deref())
            .map_err(APIError::Message)?;
        let granted = root.clone();
        let shared = run_db(self.database_path.clone(), move |connection| {
            let device = device_id(connection)?;
            let local_path = root.to_string_lossy().into_owned();
            let display_name = root
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| local_path.clone());
            let existing: Option<String> = connection
                .query_row(
                    "SELECT id FROM local_agent_scopes WHERE local_path=?1",
                    [&local_path],
                    |row| row.get(0),
                )
                .optional()?;
            let id = match existing {
                Some(id) => id,
                None => {
                    let id = format!("scope_{}", Uuid::new_v4().simple());
                    connection.execute(
                        "INSERT INTO local_agent_scopes(id,device_id,display_name,local_path,created_at) VALUES(?1,?2,?3,?4,?5)",
                        rusqlite::params![id, device, display_name, local_path, Utc::now().to_rfc3339()],
                    )?;
                    id
                }
            };
            Ok(json!({ "id": id, "displayName": display_name, "kind": "local_folder" }))
        })
        .await?;
        misty_core::files::allow_shared_folder(&granted, misty_core::files::Access::Read);
        Ok(shared)
    }

    pub fn restore_folder_grants(&self) {
        let folders = (|| -> rusqlite::Result<Vec<String>> {
            let connection = Store::at(&self.database_path).connect()?;
            let mut statement = connection.prepare("SELECT local_path FROM local_agent_scopes")?;
            let rows = statement.query_map([], |row| row.get(0))?;
            rows.collect()
        })();
        for folder in folders.unwrap_or_default() {
            misty_core::files::allow_shared_folder(
                Path::new(&folder),
                misty_core::files::Access::Read,
            );
        }
    }

    pub async fn revoke_folder_scope(&self, scope_id: String) -> APIResult<()> {
        let folder = run_db(self.database_path.clone(), move |connection| {
            let folder: Option<String> = connection
                .query_row(
                    "SELECT local_path FROM local_agent_scopes WHERE id=?1",
                    [&scope_id],
                    |row| row.get(0),
                )
                .optional()?;
            connection.execute("DELETE FROM local_agent_scopes WHERE id=?1", [scope_id])?;
            Ok(folder)
        })
        .await?;
        if let Some(folder) = folder {
            misty_core::files::revoke_shared_folder(Path::new(&folder));
        }
        Ok(())
    }
}

pub(crate) async fn run_db<T, F>(path: PathBuf, operation: F) -> APIResult<T>
where
    T: Send + 'static,
    F: FnOnce(&mut Connection) -> Result<T, rusqlite::Error> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let mut connection = Store::at(path).connect().map_err(|error| {
            APIError::Message(format!("Could not open device scope database: {error}"))
        })?;
        operation(&mut connection)
            .map_err(|error| APIError::Message(format!("Device scope operation failed: {error}")))
    })
    .await
    .map_err(|error| APIError::Message(format!("Device scope worker failed: {error}")))?
}

pub mod connected_apps;
pub mod keep_awake;
pub mod live_pages_memory;
#[cfg(target_os = "macos")]
pub(crate) mod macos_screen;
pub mod run_control;
#[cfg(test)]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
mod tests;

pub(crate) mod engines;
pub(crate) mod sessions;
pub(crate) mod host;
#[cfg(any(target_os = "macos", windows))]
pub(crate) mod buddy;
