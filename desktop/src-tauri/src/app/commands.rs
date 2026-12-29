use serde::Serialize;
use tauri::State;

use crate::app::error::APIResult;
use crate::app::runtime::MistyRuntime;
use misty_core::storage::environment::AppEnvironmentSnapshot;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    app_name: &'static str,
    version: &'static str,
    migration_stage: &'static str,
    environment: AppEnvironmentSnapshot,
}

#[tauri::command]
pub async fn app_snapshot(state: State<'_, MistyRuntime>) -> APIResult<AppSnapshot> {
    Ok(AppSnapshot {
        app_name: "Misty",
        version: env!("CARGO_PKG_VERSION"),
        migration_stage: "desktop",
        environment: state.environment.snapshot(),
    })
}
