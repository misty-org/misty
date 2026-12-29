//! The command that changes items in a linked project. The project crate does the work, for the
//! owner's other computers too.

pub use misty_core::project::item_changes::{Mutation, MutationResult};

use misty_core::project::item_changes::{apply, Owner, CHANGED, INVALID};
use tauri::Manager;

use super::{blocking, workspace_save};
use crate::agents::run_control::windows::account_of_window;
use crate::app::runtime::MistyRuntime;
use crate::engines::store;
use crate::project::workspace_folder;

#[tauri::command]
pub async fn project_workspace_mutate<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    workspace_root: String,
    request: Mutation,
) -> Result<MutationResult, String> {
    let root = workspace_folder(&webview, &account, &workspace_root).await?;
    let db = webview
        .app_handle()
        .state::<MistyRuntime>()
        .environment
        .store();
    let label = webview.label().to_owned();
    blocking(move || {
        let _guard = workspace_save::SAVES.lock().map_err(|_| CHANGED)?;
        let moves = request.moves();
        if moves && workspace_save::another_dirty_window(&label, &account) {
            return Err("Save edits in your other Misty window before moving files.".into());
        }
        let track_links = moves || matches!(&request, Mutation::Duplicate { .. });
        let mut links = if track_links {
            store::all_folders(&db)?
        } else {
            vec![]
        };
        links.sort_unstable();
        let connection = db.connect().map_err(|_| INVALID)?;
        if account_of_window(&label).as_deref() != Some(account.as_str())
            || !store::in_linked_project(&connection, &account, &root)?
        {
            return Err(INVALID.into());
        }
        let authorized = || {
            account_of_window(&label).as_deref() == Some(account.as_str())
                && store::in_linked_project(&connection, &account, &root).unwrap_or(false)
                && (!moves || !workspace_save::another_dirty_window(&label, &account))
                && (!track_links
                    || store::all_folders(&db).is_ok_and(|mut fresh| {
                        fresh.sort_unstable();
                        fresh == links
                    }))
        };
        let owner = Owner {
            account: &account,
            window: &label,
        };
        apply(owner, &root, &request, &links, &authorized)
    })
    .await
}
