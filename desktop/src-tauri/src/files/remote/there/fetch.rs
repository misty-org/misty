//! A file on another computer, fetched here to be looked at: into a folder of its own in the
//! system's temporary folder, and away again when the look is over.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::Duration,
};

use serde::Serialize;

use super::{
    ask::signed_in,
    between::{end_of, BetweenJob},
};
use crate::files::{
    blocking, files_gate,
    jobs::run_transfer,
    person_window,
    transfer::{TransferOp, TransferResult},
};

/// What another run of Misty left behind when it couldn't clean up.
const OLD: Duration = Duration::from_secs(24 * 60 * 60);

/// The folders made since Misty opened. Only these are ever removed at a page's word.
static FETCHED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn fetched() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    FETCHED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn home() -> PathBuf {
    std::env::temp_dir().join("misty-previews")
}

fn make() -> Result<PathBuf, String> {
    let folder = home().join(uuid::Uuid::new_v4().simple().to_string());
    let trouble = |error: std::io::Error| format!("Misty couldn't make room for it: {error}");
    ::files::fs::create_dir_all(&folder).map_err(trouble)?;
    // The system's temporary folder is often named through a link.
    let real = files_gate::real_path(&folder).unwrap_or(folder);
    fetched().push(real.clone());
    Ok(real)
}

fn remove(folder: &Path) {
    let known = {
        let mut fetched = fetched();
        let at = fetched.iter().position(|held| held == folder);
        at.map(|at| fetched.remove(at))
    };
    if let Some(folder) = known {
        let _ = ::files::fs::remove_dir_all(folder);
    }
}

/// Removes what this run of Misty fetched, for a quit.
pub(crate) fn clear() {
    let folders: Vec<PathBuf> = fetched().drain(..).collect();
    for folder in folders {
        let _ = ::files::fs::remove_dir_all(folder);
    }
}

/// Removes what an earlier run couldn't.
pub(crate) fn clear_old() {
    for entry in ::files::fs::read_dir(home())
        .into_iter()
        .flatten()
        .flatten()
    {
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > OLD));
        if old {
            let _ = ::files::fs::remove_dir_all(entry.path());
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Fetched {
    pub(super) path: String,
}

pub(super) fn outcome(done: Result<TransferResult, String>) -> Result<Fetched, String> {
    let result = done?;
    if let Some(path) = result.created.into_iter().next() {
        return Ok(Fetched { path });
    }
    Err(match result.failed.into_iter().next() {
        Some(failure) => failure.error,
        None => "Stopped.".to_owned(),
    })
}

/// Fetches one file of another computer to look at. Its progress goes by `op_id`, as for a copy.
#[tauri::command]
pub async fn files_fetch(
    webview: tauri::Webview,
    device: String,
    path: String,
    op_id: String,
) -> Result<Fetched, String> {
    person_window(&webview)?;
    let server = signed_in()?;
    let from = end_of(&server, Some(device))
        .await
        .ok_or("That file is on this computer.")?;
    let folder = blocking(make).await?;
    let job = BetweenJob {
        op: TransferOp::Copy,
        window: None,
        from: Some(from),
        to: None,
        sources: vec![path],
        dir: folder.display().to_string(),
        answers: HashMap::new(),
        agent: None,
        leaves: false,
        admits: None,
        server: Some(server),
    };
    let done = outcome(run_transfer(&op_id, job).await);
    if done.is_err() {
        blocking(move || {
            remove(&folder);
            Ok(())
        })
        .await?;
    }
    done
}

/// Removes a fetched file once nobody looks at it any more.
#[tauri::command]
pub async fn files_fetch_done(webview: tauri::Webview, path: String) -> Result<(), String> {
    person_window(&webview)?;
    blocking(move || {
        if let Some(folder) = Path::new(&path).parent() {
            remove(folder);
        }
        Ok(())
    })
    .await
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn only_a_folder_that_was_made_for_a_look_is_removed() {
        let folder = make().unwrap();
        std::fs::write(folder.join("a.txt"), "words").unwrap();
        let other = tempfile::tempdir().unwrap();
        remove(other.path());
        remove(folder.parent().unwrap());
        assert!(other.path().exists() && folder.exists());
        remove(&folder);
        assert!(!folder.exists());
    }

    #[test]
    fn a_look_that_was_stopped_or_failed_says_so() {
        let none = TransferResult::default();
        assert_eq!(outcome(Ok(none)).unwrap_err(), "Stopped.");
        assert_eq!(outcome(Err("No.".into())).unwrap_err(), "No.");
        let there = TransferResult {
            created: vec!["/tmp/a.txt".into()],
            ..TransferResult::default()
        };
        assert_eq!(outcome(Ok(there)).unwrap().path, "/tmp/a.txt");
    }
}
