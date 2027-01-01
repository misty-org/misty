//! What files were before a run on this computer touched them, so its edits can be reviewed.

use std::path::Path;

use misty_core::project::run_files::{run_files, RunFiles};
use misty_core::project::run_snapshots as snapshots;
use tauri::{AppHandle, Runtime, Webview};

use super::turn_rewind;

fn files_of(
    root: &Path,
    account: &str,
    run_id: &str,
    paths: &[String],
    ended: bool,
) -> Result<Option<RunFiles>, String> {
    let owned = || snapshots::read_record(root, run_id).filter(|record| record.account == account);
    let Some(mut record) = owned() else {
        return Ok(None);
    };
    if ended && record.after.is_none() {
        // The page can hear that a run ended before its last snapshot is taken.
        snapshots::finish_record(root, run_id);
        record = owned().unwrap_or(record);
    }
    run_files(root, &record, None, paths, ended)
}

/// The run's folder, the text of `paths` before it began, and what it left different. `None` when
/// this computer has no snapshot of the run.
#[tauri::command]
pub async fn agent_run_file_versions<R: Runtime>(
    app: AppHandle<R>,
    webview: Webview<R>,
    run_id: String,
    paths: Vec<String>,
    ended: bool,
) -> Result<Option<RunFiles>, String> {
    crate::project::person_window(&webview)?;
    let account = crate::agents::connected_apps::window_account(webview.label());
    let Some(root) = tauri::Manager::try_state::<crate::app::runtime::MistyRuntime>(&app)
        .and_then(|runtime| turn_rewind::root(&runtime.environment.store()))
    else {
        return Ok(None);
    };
    tokio::task::spawn_blocking(move || files_of(&root, &account, &run_id, &paths, ended))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_account_that_ran_an_agent_sees_what_it_changed() {
        let root = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.txt"), "one\n").unwrap();
        snapshots::begin_record(
            root.path(),
            "run".into(),
            "me".into(),
            "chat".into(),
            folder.path(),
        );
        std::fs::write(folder.path().join("a.txt"), "two\n").unwrap();
        // Asking right after the end doesn't wait for anyone else to note it.
        let ask = |account: &str, run: &str| {
            files_of(root.path(), account, run, &["a.txt".into()], true).unwrap()
        };
        assert_eq!(ask("me", "run").unwrap().changed, ["a.txt"]);
        assert!(ask("someone else", "run").is_none());
        assert!(ask("me", "other").is_none());
    }
}
