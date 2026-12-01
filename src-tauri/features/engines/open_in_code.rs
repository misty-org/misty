use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tauri::{Manager, State};

use super::chat_folder::pick_folder_from;
use super::commands::{blocking, person_window};
use super::store;
use crate::agents::shared_folders::check_root;
use crate::app::runtime::MistyRuntime;

fn check_parent(app: &tauri::AppHandle, folder: &Path) -> Result<(), String> {
    let protected = [app.state::<MistyRuntime>().environment.misty_dir()];
    let home = dirs::home_dir();
    check_root(&folder.join("project"), &protected, home.as_deref())
        .map_err(|_| "Projects can't go in that folder. Choose another one.".to_string())
}

#[tauri::command]
pub async fn projects_home(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
) -> Result<Option<String>, String> {
    person_window(&webview)?;
    let db = state.environment.store();
    blocking(move || Ok(store::projects_home(&db, &account))).await
}

#[tauri::command]
pub async fn projects_home_choose(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
) -> Result<Option<String>, String> {
    person_window(&webview)?;
    let Some(folder) =
        pick_folder_from(&webview, "Choose where your projects go", dirs::home_dir()).await?
    else {
        return Ok(None);
    };
    check_parent(&app, &folder)?;
    let db = state.environment.store();
    let text = folder.to_string_lossy().into_owned();
    let kept = text.clone();
    blocking(move || store::set_projects_home(&db, &account, &kept)).await?;
    Ok(Some(text))
}

#[tauri::command]
pub async fn project_parent_pick(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
) -> Result<Option<String>, String> {
    person_window(&webview)?;
    let db = state.environment.store();
    let start = {
        let (db, account) = (db.clone(), account.clone());
        blocking(move || Ok(store::projects_home(&db, &account))).await?
    }
    .map(PathBuf::from)
    .or_else(dirs::home_dir);
    let Some(folder) = pick_folder_from(&webview, "Choose where this project goes", start).await?
    else {
        return Ok(None);
    };
    check_parent(&app, &folder)?;
    Ok(Some(folder.to_string_lossy().into_owned()))
}

#[tauri::command]
pub async fn chat_folder_projects(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
) -> Result<HashMap<String, String>, String> {
    person_window(&webview)?;
    let db = state.environment.store();
    blocking(move || Ok(store::project_chats(&db, &account)?.into_iter().collect())).await
}
