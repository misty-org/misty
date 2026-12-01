use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use database::store::Store;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, Webview};

use crate::agents::run_control::turn_rewind;
use crate::agents::run_control::windows::account_of_window;
use crate::app::runtime::MistyRuntime;

const ROOT: &str = "threads";
const TURNS: &str = "turns";
const STATE: &str = "state.json";
const TURN: &str = "turn.json";
const ARTIFACTS: &str = "artifacts.json";
const BEFORE: &str = "before";
const AFTER: &str = "after";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Progress {
    current: u64,
    last: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct FileRecord {
    path: String,
    before: bool,
    after: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct TurnRecord {
    n: u64,
    run_id: String,
    account: String,
    folder: String,
    before: Option<String>,
    after: Option<String>,
    files: Vec<FileRecord>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ArtifactRecord {
    id: String,
    space: String,
    before: u64,
    after: u64,
}

struct Open {
    conversation: String,
    n: u64,
}

static OPEN: LazyLock<Mutex<HashMap<String, Open>>> = LazyLock::new(Default::default);
static OPEN_BY_THREAD: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Default::default);

fn thread_lock(conversation: &str) -> Arc<tokio::sync::Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(Default::default);
    LOCKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(conversation.to_owned())
        .or_default()
        .clone()
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn data_dir(db: &Store) -> Option<PathBuf> {
    db.path().parent()?.parent().map(Path::to_path_buf)
}

pub(crate) fn root(db: &Store) -> Option<PathBuf> {
    data_dir(db).map(|data| data.join(ROOT))
}

pub(crate) fn work_folder(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    Ok(thread_dir(db, conversation)?.join("work"))
}

fn thread_dir(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    let root = root(db).ok_or("Misty couldn't find its data folder.")?;
    Ok(root.join(super::chat_folder::folder_name(conversation)?))
}

fn turns_dir(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    Ok(thread_dir(db, conversation)?.join(TURNS))
}

fn read_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    file_access::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        file_access::fs::create_dir_all(parent).map_err(text)?;
    }
    let bytes = serde_json::to_vec(value).map_err(text)?;
    let partial = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    file_access::fs::write(&partial, bytes).map_err(text)?;
    file_access::fs::rename(&partial, path).map_err(text)
}

fn plain(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    let fine = !path.as_os_str().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    fine.then(|| path.to_path_buf())
}

fn progress(dir: &Path) -> Progress {
    read_json(&dir.join(STATE))
}

pub(crate) async fn begin(
    app: &AppHandle,
    run_id: &str,
    account: &str,
    conversation: &str,
    folder: &Path,
) {
    if conversation.is_empty() || super::chat_folder::folder_name(conversation).is_err() {
        return;
    }
    let db = app.state::<MistyRuntime>().environment.store();
    let Ok(dir) = turns_dir(&db, conversation) else {
        return;
    };
    let lock = thread_lock(conversation);
    let _held = lock.lock().await;
    let (app_handle, folder_path) = (app.clone(), folder.to_path_buf());
    let before = tokio::task::spawn_blocking(move || {
        turn_rewind::snapshot_of(&app_handle, &folder_path).ok()
    })
    .await
    .ok()
    .flatten()
    .map(|(_, id)| id.to_string());
    let (run, account, folder) = (
        run_id.to_owned(),
        account.to_owned(),
        folder.to_string_lossy().into_owned(),
    );
    let opened = tokio::task::spawn_blocking(move || -> Result<u64, String> {
        let mut state = progress(&dir);
        for dropped in state.current + 1..=state.last {
            let _ = file_access::fs::remove_dir_all(dir.join(dropped.to_string()));
        }
        let n = state.current + 1;
        let turn_dir = dir.join(n.to_string());
        let _ = file_access::fs::remove_dir_all(&turn_dir);
        write_json(
            &turn_dir.join(TURN),
            &TurnRecord {
                n,
                run_id: run,
                account,
                folder,
                before,
                ..TurnRecord::default()
            },
        )?;
        state.current = n;
        state.last = n;
        write_json(&dir.join(STATE), &state)?;
        Ok(n)
    })
    .await;
    if let Ok(Ok(n)) = opened {
        OPEN.lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                run_id.to_owned(),
                Open {
                    conversation: conversation.to_owned(),
                    n,
                },
            );
        OPEN_BY_THREAD
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(conversation.to_owned(), n);
    }
}

fn blob(repository: &git2::Repository, tree: &git2::Tree, path: &str) -> Option<Vec<u8>> {
    let entry = tree.get_path(Path::new(path)).ok()?;
    if entry.kind() != Some(git2::ObjectType::Blob) {
        return None;
    }
    repository
        .find_blob(entry.id())
        .ok()
        .map(|blob| blob.content().to_vec())
}

fn keep(into: &Path, path: &str, bytes: &[u8]) -> Result<(), String> {
    let target = into.join(plain(path).ok_or("A path Misty can't keep.")?);
    if let Some(parent) = target.parent() {
        file_access::fs::create_dir_all(parent).map_err(text)?;
    }
    file_access::fs::write(&target, bytes).map_err(text)
}

fn record_changes(root: &Path, record: &mut TurnRecord, turn_dir: &Path) -> Result<(), String> {
    let (Some(before), Some(after)) = (&record.before, &record.after) else {
        return Ok(());
    };
    if before == after {
        return Ok(());
    }
    let folder = PathBuf::from(&record.folder);
    let repository = turn_rewind::snapshot_repository(root, &folder)?;
    let id = |text: &str| git2::Oid::from_str(text).map_err(|error| error.message().to_owned());
    let old = repository
        .find_tree(id(before)?)
        .map_err(|error| error.message().to_owned())?;
    let new = repository
        .find_tree(id(after)?)
        .map_err(|error| error.message().to_owned())?;
    let diff = repository
        .diff_tree_to_tree(Some(&old), Some(&new), None)
        .map_err(|error| error.message().to_owned())?;
    let mut paths: Vec<String> = Vec::new();
    for delta in diff.deltas() {
        for file in [delta.old_file(), delta.new_file()] {
            if let Some(path) = file.path().map(|path| path.to_string_lossy().into_owned()) {
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
    }
    for path in paths {
        if plain(&path).is_none() {
            continue;
        }
        let was = blob(&repository, &old, &path);
        let is = blob(&repository, &new, &path);
        if let Some(bytes) = &was {
            keep(&turn_dir.join(BEFORE), &path, bytes)?;
        }
        if let Some(bytes) = &is {
            keep(&turn_dir.join(AFTER), &path, bytes)?;
        }
        record.files.push(FileRecord {
            path,
            before: was.is_some(),
            after: is.is_some(),
        });
    }
    Ok(())
}

pub(crate) fn end(app: &AppHandle, run_id: &str) {
    let Some(open) = OPEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(run_id)
    else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let lock = thread_lock(&open.conversation);
        let _held = lock.lock().await;
        let db = app.state::<MistyRuntime>().environment.store();
        let Ok(dir) = turns_dir(&db, &open.conversation) else {
            return;
        };
        let turn_dir = dir.join(open.n.to_string());
        let handle = app.clone();
        let _ = tokio::task::spawn_blocking(move || -> Result<(), String> {
            let mut record: TurnRecord = read_json(&turn_dir.join(TURN));
            if record.n != open.n {
                return Ok(());
            }
            let folder = PathBuf::from(&record.folder);
            if let Ok((root, after)) = turn_rewind::snapshot_of(&handle, &folder) {
                record.after = Some(after.to_string());
                record_changes(&root, &mut record, &turn_dir)?;
            }
            write_json(&turn_dir.join(TURN), &record)
        })
        .await;
        let mut by_thread = OPEN_BY_THREAD
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if by_thread.get(&open.conversation) == Some(&open.n) {
            by_thread.remove(&open.conversation);
        }
    });
}

pub(crate) fn note_artifact(
    app: &AppHandle,
    conversation: &str,
    space: &str,
    id: &str,
    before: u64,
    after: u64,
) {
    let Some(n) = OPEN_BY_THREAD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(conversation)
        .copied()
    else {
        return;
    };
    let db = app.state::<MistyRuntime>().environment.store();
    let Ok(dir) = turns_dir(&db, conversation) else {
        return;
    };
    let path = dir.join(n.to_string()).join(ARTIFACTS);
    let mut records: Vec<ArtifactRecord> = read_json(&path);
    match records.iter_mut().find(|record| record.id == id) {
        Some(record) => record.after = after,
        None => records.push(ArtifactRecord {
            id: id.to_owned(),
            space: space.to_owned(),
            before,
            after,
        }),
    }
    let _ = write_json(&path, &records);
}

pub(crate) fn forget(db: &Store, conversation: &str) {
    if let Ok(dir) = thread_dir(db, conversation) {
        let _ = file_access::fs::remove_dir_all(dir);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnView {
    n: u64,
    run_id: String,
    files: Vec<String>,
    artifacts: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadTurns {
    current: u64,
    turns: Vec<TurnView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnMoved {
    current: u64,
}

fn window_account(webview: &Webview) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only a profile's window can rewind a chat.".into());
    }
    account_of_window(webview.label()).ok_or_else(|| "This window has no account.".into())
}

fn turns_of(dir: &Path) -> ThreadTurns {
    let state = progress(dir);
    let turns = (1..=state.last)
        .map(|n| {
            let turn_dir = dir.join(n.to_string());
            let record: TurnRecord = read_json(&turn_dir.join(TURN));
            let artifacts: Vec<ArtifactRecord> = read_json(&turn_dir.join(ARTIFACTS));
            TurnView {
                n,
                run_id: record.run_id,
                files: record.files.into_iter().map(|file| file.path).collect(),
                artifacts: artifacts.len(),
            }
        })
        .collect();
    ThreadTurns {
        current: state.current,
        turns,
    }
}

fn owned_by(dir: &Path, account: &str, last: u64) -> bool {
    (1..=last).all(|n| {
        let record: TurnRecord = read_json(&dir.join(n.to_string()).join(TURN));
        record.account.is_empty() || record.account == account
    })
}

fn put_files(turn_dir: &Path, record: &TurnRecord, forward: bool) -> Result<(), String> {
    let folder = PathBuf::from(&record.folder);
    if record.files.is_empty() {
        return Ok(());
    }
    file_access::check(&folder, file_access::Access::Write).map_err(text)?;
    let side = if forward { AFTER } else { BEFORE };
    for file in &record.files {
        let Some(relative) = plain(&file.path) else {
            continue;
        };
        let target = folder.join(&relative);
        let present = if forward { file.after } else { file.before };
        if present {
            let bytes = file_access::fs::read(turn_dir.join(side).join(&relative)).map_err(text)?;
            if let Some(parent) = target.parent() {
                file_access::fs::create_dir_all(parent).map_err(text)?;
            }
            file_access::fs::write(&target, bytes).map_err(text)?;
        } else if file_access::fs::is_file(&target) {
            file_access::fs::remove_file(&target).map_err(text)?;
        }
    }
    Ok(())
}

async fn put_artifacts(records: Vec<ArtifactRecord>, forward: bool) -> Result<(), String> {
    if records.is_empty() {
        return Ok(());
    }
    let server = crate::server_api::active()?;
    for record in records {
        let version = if forward { record.after } else { record.before };
        if version == 0 {
            continue;
        }
        crate::artifacts::restore(&server, &record.space, &record.id, version).await?;
    }
    Ok(())
}

async fn step(
    app: &AppHandle,
    webview: &Webview,
    conversation: &str,
    to_turn: u64,
    forward: bool,
) -> Result<TurnMoved, String> {
    let account = window_account(webview)?;
    let db = app.state::<MistyRuntime>().environment.store();
    let dir = turns_dir(&db, conversation)?;
    let lock = thread_lock(conversation);
    let _held = lock.lock().await;
    if OPEN_BY_THREAD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .contains_key(conversation)
    {
        return Err("This thread is in the middle of a turn. Wait for it to end.".into());
    }
    let mut state = progress(&dir);
    if !owned_by(&dir, &account, state.last) {
        return Err("This thread isn't yours to rewind.".into());
    }
    let turns: Vec<u64> = if forward {
        if to_turn <= state.current || to_turn > state.last {
            return Ok(TurnMoved {
                current: state.current,
            });
        }
        (state.current + 1..=to_turn).collect()
    } else {
        if to_turn >= state.current {
            return Ok(TurnMoved {
                current: state.current,
            });
        }
        (to_turn + 1..=state.current).rev().collect()
    };
    for n in turns {
        let turn_dir = dir.join(n.to_string());
        let record: TurnRecord = read_json(&turn_dir.join(TURN));
        let artifacts: Vec<ArtifactRecord> = read_json(&turn_dir.join(ARTIFACTS));
        let placed = {
            let turn_dir = turn_dir.clone();
            tokio::task::spawn_blocking(move || put_files(&turn_dir, &record, forward))
                .await
                .map_err(text)?
        };
        placed?;
        put_artifacts(artifacts, forward).await?;
        state.current = if forward { n } else { n - 1 };
        write_json(&dir.join(STATE), &state)?;
    }
    let (db, account, conversation) = (db.clone(), account, conversation.to_owned());
    tokio::task::spawn_blocking(move || super::store::forget_session(&db, &account, &conversation))
        .await
        .map_err(text)??;
    Ok(TurnMoved {
        current: state.current,
    })
}

#[tauri::command]
pub async fn thread_turns(
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
) -> Result<ThreadTurns, String> {
    let account = window_account(&webview)?;
    let dir = turns_dir(&state.environment.store(), &conversation_id)?;
    tokio::task::spawn_blocking(move || {
        let state = progress(&dir);
        if !owned_by(&dir, &account, state.last) {
            return Err("This thread isn't yours.".to_string());
        }
        Ok(turns_of(&dir))
    })
    .await
    .map_err(text)?
}

#[tauri::command]
pub async fn thread_rewind(
    app: AppHandle,
    webview: Webview,
    conversation_id: String,
    to_turn: u64,
) -> Result<TurnMoved, String> {
    step(&app, &webview, &conversation_id, to_turn, false).await
}

#[tauri::command]
pub async fn thread_forward(
    app: AppHandle,
    webview: Webview,
    conversation_id: String,
    to_turn: u64,
) -> Result<TurnMoved, String> {
    step(&app, &webview, &conversation_id, to_turn, true).await
}

#[cfg(test)]
#[path = "thread_turns_tests.rs"]
mod tests;
