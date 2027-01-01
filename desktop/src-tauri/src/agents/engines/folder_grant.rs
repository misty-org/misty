//! A folder an engine was refused, granted from the chat: the chat names the path the engine wanted,
//! and native code works out the folder, asks the person in a system dialog nothing in a window can
//! answer, and makes that folder one of their projects. The renderer never decides.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use tauri::State;

use super::commands::space_key;
use super::store;
use crate::agents::shared_folders::check_root;
use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

pub(crate) fn grant_dir_for(path: &str) -> Result<PathBuf, String> {
    let asked = Path::new(path.trim());
    if !asked.is_absolute()
        || asked
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err("That path can't be granted as a folder.".into());
    }
    let looks_like_file = asked
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name.rsplit_once('.').is_some_and(|(stem, ending)| {
                !stem.is_empty() && !ending.is_empty() && ending.len() <= 12
            })
        });
    let folder = if looks_like_file {
        asked.parent().unwrap_or(asked)
    } else {
        asked
    };
    Ok(folder.components().collect())
}

#[tauri::command]
pub fn space_folder_grant_scope(webview: tauri::Webview, path: String) -> Result<String, String> {
    person_window(&webview)?;
    Ok(grant_dir_for(&path)?.to_string_lossy().to_string())
}

/// The folders this person linked that are there now.
#[tauri::command]
pub async fn space_folders_linked(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
) -> Result<Vec<String>, String> {
    person_window(&webview)?;
    let db = state.environment.store();
    tokio::task::spawn_blocking(move || {
        let folders = store::folders_of(&db, &account)?;
        Ok(folders
            .into_iter()
            .filter(|folder| {
                misty_core::files::fs::metadata(folder).is_ok_and(|found| found.is_dir())
            })
            .map(|folder| folder.to_string_lossy().into_owned())
            .collect())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Tells the program that answers the person's other devices which folders they linked. It opens
/// those projects and no others, and keeps the list while Misty is closed. `ssh` names the folders that the
/// person opened on their servers. Each server checks them again. `workspaces` says which workspace opens which folder
/// here, so a chat that starts while Misty is closed shows up where it belongs.
async fn share(
    db: misty_core::storage::store::Store,
    account: String,
    ssh: Option<Vec<String>>,
    workspaces: Option<BTreeMap<String, PathBuf>>,
) -> Result<(), String> {
    // Nobody is signed in to it, so it answers no other device.
    let Ok(host) = crate::host::current() else {
        return Ok(());
    };
    let folders = crate::files::blocking(move || store::folders_of(&db, &account)).await?;
    host.request(misty_core::protocol::ClientMessage::ProjectFoldersLinked {
        folders,
        ssh,
        workspaces,
    })
    .await
    .map(|_| ())
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn space_folders_share(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    ssh: Option<Vec<String>>,
    workspaces: Option<BTreeMap<String, PathBuf>>,
) -> Result<(), String> {
    person_window(&webview)?;
    share(state.environment.store(), account, ssh, workspaces).await
}

/// Forgets a linked folder, and ends what runs in it. Nothing in the folder is touched.
#[tauri::command]
pub async fn space_folder_forget(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    path: String,
) -> Result<(), String> {
    person_window(&webview)?;
    unlink(state.environment.store(), account, path).await
}

/// Links a folder Misty made itself, such as a shared workspace's copy of its project.
pub(crate) async fn link_own(
    db: misty_core::storage::store::Store,
    account: String,
    folder: PathBuf,
) -> Result<(), String> {
    let (shared, owner) = (db.clone(), account.clone());
    let new = crate::files::blocking(move || {
        misty_core::files::allow_linked_folder(&folder);
        if store::folders_of(&db, &account)?.contains(&folder) {
            return Ok(false);
        }
        store::add_project(&db, &account, &folder.to_string_lossy()).map(|()| true)
    })
    .await?;
    if new {
        // The folder is linked here either way. The list is sent again the next time Misty opens.
        if let Err(error) = share(shared, owner, None, None).await {
            eprintln!("Couldn't open a linked folder to the person's other devices: {error}");
        }
    }
    Ok(())
}

pub(crate) async fn unlink(
    db: misty_core::storage::store::Store,
    account: String,
    path: String,
) -> Result<(), String> {
    let (shared, owner) = (db.clone(), account.clone());
    crate::files::blocking(move || {
        store::remove_project(&db, &account, &path)?;
        let folder = Path::new(&path);
        if !store::all_folders(&db)?.iter().any(|kept| kept == folder) {
            misty_core::files::revoke_linked_folder(folder);
        }
        super::runs::stop_in(&account, folder);
        Ok::<_, String>(())
    })
    .await?;
    share(shared, owner, None, None).await.map_err(|error| {
        format!("Your other devices may still open this folder until Misty opens again: {error}")
    })
}

#[tauri::command]
pub async fn space_folder_grant(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    space: String,
    path: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    person_window(&webview)?;
    let space = space_key(&space)?;
    let folder = grant_dir_for(&path)?;
    let protected = [state.environment.misty_dir()];
    let home = dirs::home_dir();
    check_root(&folder, &protected, home.as_deref())?;
    let (send, receive) = tokio::sync::oneshot::channel();
    app.dialog()
        .message(format!(
            "Agents you start in \u{201c}{}\u{201d} will be able to read and change its files. \
             You can remove it in Hub, under Permits.",
            folder.display()
        ))
        .title("Allow folder")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Allow folder".to_owned(),
            "Cancel".to_owned(),
        ))
        .show(move |answer| {
            let _ = send.send(answer);
        });
    if !receive.await.unwrap_or(false) {
        return Ok(None);
    }
    misty_core::files::allow_linked_folder(&folder);
    let real = misty_core::files::fs::create_dir_all(&folder)
        .and_then(|()| misty_core::files::fs::canonicalize(&folder))
        .map_err(|error| {
            misty_core::files::revoke_linked_folder(&folder);
            error.to_string()
        })?;
    if real != folder {
        misty_core::files::revoke_linked_folder(&folder);
        check_root(&real, &protected, home.as_deref())?;
        misty_core::files::allow_linked_folder(&real);
    }
    let text = real.to_string_lossy().to_string();
    let (db, kept) = (state.environment.store(), text.clone());
    let _ = space;
    let (shared, owner) = (db.clone(), account.clone());
    tokio::task::spawn_blocking(move || store::add_project(&db, &account, &kept))
        .await
        .map_err(|error| error.to_string())??;
    // The folder is linked here either way. The list is sent again the next time Misty opens.
    if let Err(error) = share(shared, owner, None, None).await {
        eprintln!("Couldn't open a linked folder to the person's other devices: {error}");
    }
    Ok(Some(text))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_file_grants_its_folder_and_a_folder_itself() {
        assert_eq!(
            grant_dir_for("/Users/me/notes/plan.md").unwrap(),
            PathBuf::from("/Users/me/notes")
        );
        assert_eq!(
            grant_dir_for("/Users/me/notes").unwrap(),
            PathBuf::from("/Users/me/notes")
        );
        assert_eq!(
            grant_dir_for("/Users/me/notes/").unwrap(),
            PathBuf::from("/Users/me/notes")
        );
        assert_eq!(
            grant_dir_for("/Users/me/.config").unwrap(),
            PathBuf::from("/Users/me/.config")
        );
    }

    #[test]
    fn relative_and_climbing_paths_are_refused() {
        for path in ["notes/plan.md", "/Users/me/../other", "", "~/notes"] {
            assert!(grant_dir_for(path).is_err(), "{path}");
        }
    }
}
