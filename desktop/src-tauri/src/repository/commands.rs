use std::path::PathBuf;

use tauri::State;

use super::clones::{self, RepositoryClone};
use super::discover::{self, DiscoveredRepo};

use super::remote;
use crate::app::runtime::MistyRuntime;
use crate::files::pick::{pick_one, Pick};
use crate::project::person_window;

fn checked_account(account: &str) -> Result<&str, String> {
    let fine =
        !account.is_empty() && account.len() <= 256 && !account.chars().any(char::is_control);
    fine.then_some(account)
        .ok_or_else(|| "That account isn't signed in here.".to_string())
}

pub(crate) fn protected(state: &MistyRuntime) -> Vec<PathBuf> {
    let db = state.environment.store();
    let mut folders = vec![state.environment.misty_dir()];
    if let Some(data) = db.path().parent().and_then(|parent| parent.parent()) {
        folders.push(data.to_path_buf());
    }
    folders
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn repository_clone(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    url: Option<String>,
    // A folder the person already linked. Without it they pick one here.
    parent: Option<String>,
    workbench: Option<super::project_checkout::Request>,
) -> Result<Option<RepositoryClone>, String> {
    person_window(&webview)?;
    let account = checked_account(&account)?.to_owned();
    if let Some(project) = workbench {
        if url.is_some() {
            return Err("Choose one repository.".into());
        }
        return super::project_checkout::pick(&webview, &state, account, project).await;
    }
    let url = url.ok_or("Choose a repository.")?;
    let url = remote::checked_url(&url)?;
    let name =
        remote::repository_name(&url).ok_or("Misty can't name a folder after that repository.")?;
    let parent = match parent {
        Some(parent) => crate::project::linked_path(&app, &account, &parent).await?,
        None => {
            let title = format!("Choose where to put {name}");
            let Some(parent) = pick_one(&webview, Pick::folder(&title)).await? else {
                return Ok(None);
            };
            parent
        }
    };
    let (db, protected) = (state.environment.store(), protected(&state));
    blocking(move || {
        let git = clones::require_git()?;
        clones::clone_into(&db, &git, &account, &url, &parent, &protected).map(Some)
    })
    .await
}

#[tauri::command]
pub async fn repository_discover_repos(
    webview: tauri::Webview,
    root: String,
) -> Result<Vec<DiscoveredRepo>, String> {
    person_window(&webview)?;
    blocking(move || discover::discover_repos(std::path::Path::new(&root))).await
}
