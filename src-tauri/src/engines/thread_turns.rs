use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use storage::store::Store;
use tauri::{AppHandle, Manager, State, Webview};

use crate::agents::run_control::turn_rewind;
use crate::agents::run_control::windows::account_of_window;
use crate::app::runtime::MistyRuntime;

mod working_file;
pub use working_file::WorkingFileRequest;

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
    #[serde(default)]
    started_ms: i64,
    #[serde(default)]
    ended_ms: i64,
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

fn thread_dir(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    let root = root(db).ok_or("Misty couldn't find its data folder.")?;
    Ok(root.join(super::chat_folder::folder_name(conversation)?))
}

fn turns_dir(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    Ok(thread_dir(db, conversation)?.join(TURNS))
}

fn read_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    ::files::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        ::files::fs::create_dir_all(parent).map_err(text)?;
    }
    let bytes = serde_json::to_vec(value).map_err(text)?;
    let partial = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    ::files::fs::write(&partial, bytes).map_err(text)?;
    ::files::fs::rename(&partial, path).map_err(text)
}

fn plain(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    let fine = !path.as_os_str().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    fine.then(|| path.to_path_buf())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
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
            let _ = ::files::fs::remove_dir_all(dir.join(dropped.to_string()));
        }
        let n = state.current + 1;
        let turn_dir = dir.join(n.to_string());
        let _ = ::files::fs::remove_dir_all(&turn_dir);
        write_json(
            &turn_dir.join(TURN),
            &TurnRecord {
                n,
                run_id: run,
                account,
                folder,
                before,
                started_ms: now_ms(),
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
        ::files::fs::create_dir_all(parent).map_err(text)?;
    }
    ::files::fs::write(&target, bytes).map_err(text)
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
            record.ended_ms = now_ms();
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
        let _ = ::files::fs::remove_dir_all(dir);
    }
}

fn window_account(webview: &Webview) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only a profile's window can rewind a chat.".into());
    }
    account_of_window(webview.label()).ok_or_else(|| "This window has no account.".into())
}

fn owned_by(dir: &Path, account: &str, last: u64) -> bool {
    (1..=last).all(|n| {
        let record: TurnRecord = read_json(&dir.join(n.to_string()).join(TURN));
        record.account.is_empty() || record.account == account
    })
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

fn relink(
    db: &Store,
    account: &str,
    conversation: &str,
    records: &[ArtifactRecord],
    forward: bool,
) {
    for record in records {
        let version = if forward { record.after } else { record.before };
        if version == 0 {
            continue;
        }
        let Some(path) = crate::artifacts::outputs::path_of(db, account, conversation, &record.id)
        else {
            continue;
        };
        let link = crate::artifacts::outputs::Link {
            space: record.space.clone(),
            id: record.id.clone(),
            version,
        };
        let _ = crate::artifacts::outputs::remember(db, account, conversation, &path, &link);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnArtifactsMoved {
    moved: usize,
    elsewhere: Vec<String>,
}

#[tauri::command]
pub async fn thread_turn_artifacts(
    app: AppHandle,
    webview: Webview,
    conversation_id: String,
    run_ids: Vec<String>,
    forward: bool,
) -> Result<TurnArtifactsMoved, String> {
    let account = window_account(&webview)?;
    let db = app.state::<MistyRuntime>().environment.store();
    let dir = turns_dir(&db, &conversation_id)?;
    let lock = thread_lock(&conversation_id);
    let _held = lock.lock().await;
    let wanted: HashSet<String> = run_ids
        .iter()
        .filter(|id| !id.is_empty())
        .cloned()
        .collect();
    let owner = account.clone();
    let mut found = tokio::task::spawn_blocking(move || {
        let state = progress(&dir);
        (1..=state.last)
            .filter_map(|n| {
                let turn_dir = dir.join(n.to_string());
                let record: TurnRecord = read_json(&turn_dir.join(TURN));
                if !wanted.contains(&record.run_id)
                    || (!record.account.is_empty() && record.account != owner)
                {
                    return None;
                }
                let artifacts: Vec<ArtifactRecord> = read_json(&turn_dir.join(ARTIFACTS));
                Some((n, record.run_id, artifacts))
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(text)?;
    if forward {
        found.sort_by_key(|(n, _, _)| *n);
    } else {
        found.sort_by_key(|(n, _, _)| std::cmp::Reverse(*n));
    }
    let here: HashSet<&str> = found.iter().map(|(_, run, _)| run.as_str()).collect();
    let elsewhere = run_ids
        .iter()
        .filter(|id| !id.is_empty() && !here.contains(id.as_str()))
        .cloned()
        .collect();
    let mut moved = 0;
    for (_, _, artifacts) in &found {
        put_artifacts(artifacts.clone(), forward).await?;
        relink(&db, &account, &conversation_id, artifacts, forward);
        moved += artifacts
            .iter()
            .filter(|record| (if forward { record.after } else { record.before }) != 0)
            .count();
    }
    Ok(TurnArtifactsMoved { moved, elsewhere })
}

const MOST_SHOWN: usize = 256 * 1024;
const MOST_COUNTED: usize = 4 * 1024 * 1024;
const MOST_FILES: usize = 200;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    path: String,
    relative: String,
    before: Option<String>,
    after: Option<String>,
    added: usize,
    removed: usize,
    binary: bool,
    large: bool,
    created: bool,
    deleted: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceChanges {
    kind: &'static str,
    root: String,
    files: Vec<FileChange>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnScope {
    n: u64,
    run_id: String,
    files: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatChanges {
    current: u64,
    turns: Vec<TurnScope>,
    places: Vec<PlaceChanges>,
    large: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    working_file: Option<working_file::WorkingFile>,
}

pub(crate) fn file_change(
    path: &Path,
    relative: String,
    was: Option<Vec<u8>>,
    is: Option<Vec<u8>>,
) -> Option<FileChange> {
    if was == is {
        return None;
    }
    let binary = [&was, &is]
        .into_iter()
        .flatten()
        .any(|bytes| bytes.contains(&0) || std::str::from_utf8(bytes).is_err());
    let size = was
        .as_ref()
        .map_or(0, Vec::len)
        .max(is.as_ref().map_or(0, Vec::len));
    let (mut added, mut removed) = (0, 0);
    if !binary && size <= MOST_COUNTED {
        let old = was.as_deref().unwrap_or_default();
        let new = is.as_deref().unwrap_or_default();
        if let Ok(patch) = git2::Patch::from_buffers(old, None, new, None, None) {
            if let Ok((_, adds, dels)) = patch.line_stats() {
                added = adds;
                removed = dels;
            }
        }
    }
    let large = !binary && size > MOST_SHOWN;
    let text = |bytes: &Option<Vec<u8>>| {
        if binary || large {
            None
        } else {
            bytes
                .as_ref()
                .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        }
    };
    Some(FileChange {
        path: path.to_string_lossy().into_owned(),
        relative,
        before: text(&was),
        after: text(&is),
        added,
        removed,
        binary,
        large,
        created: was.is_none(),
        deleted: is.is_none(),
    })
}

fn kept(turn_dir: &Path, side: &str, path: &str) -> Option<Vec<u8>> {
    ::files::fs::read(turn_dir.join(side).join(plain(path)?)).ok()
}

fn working_changes(dir: &Path, turn: Option<u64>) -> (String, Vec<FileChange>) {
    let state = progress(dir);
    let range: Vec<u64> = match turn {
        Some(n) if n >= 1 && n <= state.current => vec![n],
        Some(_) => Vec::new(),
        None => (1..=state.current).collect(),
    };
    let mut folder = String::new();
    let mut order: Vec<String> = Vec::new();
    let mut first: HashMap<String, Option<Vec<u8>>> = HashMap::new();
    let mut last: HashMap<String, Option<Vec<u8>>> = HashMap::new();
    for n in range {
        let turn_dir = dir.join(n.to_string());
        let record: TurnRecord = read_json(&turn_dir.join(TURN));
        if !record.folder.is_empty() {
            folder = record.folder.clone();
        }
        for file in &record.files {
            if !first.contains_key(&file.path) {
                order.push(file.path.clone());
                first.insert(
                    file.path.clone(),
                    file.before
                        .then(|| kept(&turn_dir, BEFORE, &file.path))
                        .flatten(),
                );
            }
            last.insert(
                file.path.clone(),
                file.after
                    .then(|| kept(&turn_dir, AFTER, &file.path))
                    .flatten(),
            );
        }
    }
    let root = PathBuf::from(&folder);
    let files = order
        .into_iter()
        .filter_map(|path| {
            let was = first.remove(&path).flatten();
            let is = last.remove(&path).flatten();
            file_change(&root.join(&path), path, was, is)
        })
        .collect();
    (folder, files)
}

fn turn_window(dir: &Path, turn: Option<u64>) -> Option<(i64, i64)> {
    let n = turn?;
    let record: TurnRecord = read_json(&dir.join(n.to_string()).join(TURN));
    (record.started_ms > 0).then(|| {
        (
            record.started_ms,
            if record.ended_ms > 0 {
                record.ended_ms
            } else {
                i64::MAX
            },
        )
    })
}

#[tauri::command]
pub async fn chat_changes(
    app: AppHandle,
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
    turn: Option<u64>,
    working_file: Option<WorkingFileRequest>,
) -> Result<ChatChanges, String> {
    let account = window_account(&webview)?;
    let db = state.environment.store();
    let dir = turns_dir(&db, &conversation_id)?;
    let owner = account.clone();
    let _held = if working_file.is_some() {
        Some(thread_lock(&conversation_id).lock_owned().await)
    } else {
        None
    };
    let changes = tokio::task::spawn_blocking(move || {
        let state = progress(&dir);
        if !owned_by(&dir, &account, state.last) {
            return Err("This thread isn't yours.".to_string());
        }
        let turns = (1..=state.current)
            .map(|n| {
                let record: TurnRecord = read_json(&dir.join(n.to_string()).join(TURN));
                TurnScope {
                    n,
                    run_id: record.run_id,
                    files: record.files.len(),
                }
            })
            .collect();
        let (folder, files) = working_changes(&dir, turn);
        let mut places = Vec::new();
        if !files.is_empty() {
            places.push(PlaceChanges {
                kind: "chat",
                root: folder,
                files,
            });
        }
        let window = match turn {
            Some(_) => turn_window(&dir, turn),
            None => Some((0, i64::MAX)),
        };
        if let Some((from, until)) = window {
            for (root, files) in crate::agents::lent_changes::changes(
                &app,
                &db,
                &account,
                &conversation_id,
                from,
                until,
            ) {
                places.push(PlaceChanges {
                    kind: "lent",
                    root,
                    files,
                });
            }
        }
        let total: usize = places.iter().map(|place| place.files.len()).sum();
        let large = total > MOST_FILES
            || places
                .iter()
                .flat_map(|place| &place.files)
                .any(|file| file.large);
        if total > MOST_FILES {
            for place in &mut places {
                for file in &mut place.files {
                    file.before = None;
                    file.after = None;
                    file.large = true;
                }
            }
        }
        let mut changes = ChatChanges {
            current: state.current,
            turns,
            places,
            large,
            working_file: None,
        };
        if let (Some(turn), Some(request)) = (turn, working_file) {
            changes.working_file =
                working_file::resolve(&db, &conversation_id, &account, &changes, turn, request);
        }
        Ok::<_, String>(changes)
    })
    .await
    .map_err(text)??;
    if window_account(&webview)? != owner {
        return Err("This thread isn't yours.".into());
    }
    Ok(changes)
}

#[cfg(test)]
#[path = "thread_turns_tests.rs"]
mod tests;
