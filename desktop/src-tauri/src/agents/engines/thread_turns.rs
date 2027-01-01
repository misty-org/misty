pub(crate) use misty_agents::starts::thread_turns::*;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex};

pub(crate) use misty_core::clock::now_ms;
use misty_core::storage::store::Store;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, Webview};

use crate::agents::run_control::turn_rewind;
use crate::agents::run_control::windows::account_of_window;
use crate::app::runtime::MistyRuntime;

mod working_file;
pub use working_file::WorkingFileRequest;

pub(crate) const ARTIFACTS: &str = "artifacts.json";
pub(crate) const BEFORE: &str = "before";
pub(crate) const AFTER: &str = "after";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct ArtifactRecord {
    pub(crate) id: String,
    pub(crate) space: String,
    pub(crate) before: u64,
    pub(crate) after: u64,
}

struct Open {
    conversation: String,
    n: u64,
}

static OPEN: LazyLock<Mutex<HashMap<String, Open>>> = LazyLock::new(Default::default);
static OPEN_BY_THREAD: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Default::default);
static NATIVE_BY_RUN: LazyLock<Mutex<HashMap<String, (Option<String>, Option<String>)>>> =
    LazyLock::new(Default::default);

pub(crate) fn plain(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    let fine = !path.as_os_str().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    fine.then(|| path.to_path_buf())
}

pub(crate) fn note_native(
    run_id: &str,
    native_turn_id: Option<&str>,
    native_message_id: Option<&str>,
) {
    if run_id.is_empty() || (native_turn_id.is_none() && native_message_id.is_none()) {
        return;
    }
    let mut map = NATIVE_BY_RUN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let entry = map.entry(run_id.to_owned()).or_default();
    if let Some(turn_id) = native_turn_id.filter(|id| !id.is_empty()) {
        entry.0 = Some(turn_id.to_owned());
    }
    if let Some(message_id) = native_message_id.filter(|id| !id.is_empty()) {
        entry.1 = Some(message_id.to_owned());
    }
}

pub(crate) fn native_ids_for_run(
    db: &Store,
    conversation: &str,
    run_id: &str,
) -> Option<(u64, Option<String>, Option<String>)> {
    let dir = turns_dir(db, conversation).ok()?;
    let state = progress(&dir);
    for n in (1..=state.last).rev() {
        let record: TurnRecord = read_json(&dir.join(n.to_string()).join(TURN));
        if record.n == n && record.run_id == run_id {
            return Some((n, record.native_turn_id, record.native_message_id));
        }
    }
    None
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
        misty_core::files::fs::create_dir_all(parent).map_err(text)?;
    }
    misty_core::files::fs::write(&target, bytes).map_err(text)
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

/// Follows a turn that `misty-agents` began, so the app can say what it changed once it is over. A turn that an agent
/// started for another one has no place of its own in the thread.
pub(crate) fn follow(db: &Store, run_id: &str, conversation: &str) {
    let Ok(dir) = turns_dir(db, conversation) else {
        return;
    };
    let n = progress(&dir).current;
    let record: TurnRecord = read_json(&dir.join(n.to_string()).join(TURN));
    if record.n != n || record.run_id != run_id {
        return;
    }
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

pub(crate) fn end(app: &AppHandle, run_id: &str) {
    let Some(open) = OPEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(run_id)
    else {
        return;
    };
    let native_ids = NATIVE_BY_RUN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(run_id);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let db = app.state::<MistyRuntime>().environment.store();
        let _held = hold(&db, &open.conversation).await;
        let Ok(dir) = turns_dir(&db, &open.conversation) else {
            return;
        };
        let turn_dir = dir.join(open.n.to_string());
        let _ = tokio::task::spawn_blocking(move || -> Result<(), String> {
            let mut record: TurnRecord = read_json(&turn_dir.join(TURN));
            if record.n != open.n {
                return Ok(());
            }
            let folder = PathBuf::from(&record.folder);
            record.ended_ms = now_ms();
            if let Some((turn_id, message_id)) = native_ids {
                if turn_id.is_some() {
                    record.native_turn_id = turn_id;
                }
                if message_id.is_some() {
                    record.native_message_id = message_id;
                }
            }
            if let Ok((root, after)) = turn_rewind::snapshot_of(&db, &folder) {
                // The next turn can be at work by now. What was there before it is what this one left.
                let next = open.n + 1;
                let next: TurnRecord = read_json(&dir.join(next.to_string()).join(TURN));
                record.after = Some(next)
                    .filter(|next| next.n == open.n + 1)
                    .and_then(|next| next.before)
                    .or_else(|| Some(after.to_string()));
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
        let _ = misty_core::files::fs::remove_dir_all(dir);
    }
}

pub(crate) fn window_account(webview: &Webview) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only a profile's window can rewind a chat.".into());
    }
    account_of_window(webview.label()).ok_or_else(|| "This window has no account.".into())
}

pub(crate) fn owned_by(dir: &Path, account: &str, last: u64) -> bool {
    (1..=last).all(|n| {
        let record: TurnRecord = read_json(&dir.join(n.to_string()).join(TURN));
        record.account.is_empty() || record.account == account
    })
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

pub(crate) fn kept(turn_dir: &Path, side: &str, path: &str) -> Option<Vec<u8>> {
    misty_core::files::fs::read(turn_dir.join(side).join(plain(path)?)).ok()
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

fn git_folder_working_changes(root: &Path) -> Vec<FileChange> {
    if !misty_core::files::fs::is_dir(root) {
        return Vec::new();
    }
    let output = std::process::Command::new("git")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "status",
            "--porcelain",
            "-z",
            "-uall",
        ])
        .env("GIT_TERMINAL_PROMPT", "0")
        .current_dir(root)
        .output();
    let Ok(out) = output else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let mut files = Vec::new();
    let mut entries = out.stdout.split(|b| *b == 0);
    while let Some(raw) = entries.next() {
        if raw.len() < 4 {
            continue;
        }
        let code = &raw[..2];
        let rel = String::from_utf8_lossy(&raw[3..]).into_owned();
        if code[0] == b'R' || code[0] == b'C' || code[1] == b'R' || code[1] == b'C' {
            let _ = entries.next();
        }
        if rel.is_empty() || plain(&rel).is_none() {
            continue;
        }
        let full = root.join(&rel);
        let after = misty_core::files::fs::symlink_metadata(&full)
            .ok()
            .filter(|md| !md.file_type().is_symlink() && md.file_type().is_file())
            .and_then(|_| misty_core::files::fs::read(&full).ok());
        let before = if code == b"??" {
            None
        } else {
            std::process::Command::new("git")
                .args([
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "core.hooksPath=/dev/null",
                    "show",
                    &format!("HEAD:{rel}"),
                ])
                .env("GIT_TERMINAL_PROMPT", "0")
                .current_dir(root)
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| o.stdout)
        };
        if let Some(change) = file_change(&full, rel, before, after) {
            files.push(change);
        }
        if files.len() >= MOST_FILES {
            break;
        }
    }
    files
}

#[tauri::command]
pub async fn chat_changes(
    app: AppHandle,
    webview: Webview,
    state: State<'_, MistyRuntime>,
    conversation_id: String,
    turn: Option<u64>,
    working_file: Option<WorkingFileRequest>,
    extra_roots: Option<Vec<String>>,
) -> Result<ChatChanges, String> {
    let account = window_account(&webview)?;
    let db = state.environment.store();
    let dir = turns_dir(&db, &conversation_id)?;
    let owner = account.clone();
    let _held = if working_file.is_some() {
        Some(hold(&db, &conversation_id).await)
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
                root: folder.clone(),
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
        if turn.is_none() {
            if let Some(roots) = extra_roots {
                let mut seen: std::collections::HashSet<String> = places
                    .iter()
                    .flat_map(|p| {
                        let raw = p.root.clone();
                        let canon = misty_core::files::fs::canonicalize(Path::new(&raw))
                            .ok()
                            .map(|c| c.to_string_lossy().into_owned());
                        std::iter::once(raw).chain(canon)
                    })
                    .collect();
                for root_str in roots {
                    let trimmed = root_str.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let asked = Path::new(trimmed);
                    if !asked.is_absolute()
                        || asked
                            .components()
                            .any(|part| matches!(part, Component::ParentDir))
                    {
                        continue;
                    }
                    let Ok(canon) = misty_core::files::fs::canonicalize(asked) else {
                        continue;
                    };
                    if !misty_core::files::fs::is_dir(&canon) {
                        continue;
                    }
                    // Require the folder to be linked to this account (or covered by an active file grant).
                    if !crate::engines::store::is_linked(&db, &account, &canon).unwrap_or(false) {
                        continue;
                    }
                    let canon_str = canon.to_string_lossy().into_owned();
                    if !seen.insert(canon_str.clone()) {
                        continue;
                    }
                    let extra_files = git_folder_working_changes(&canon);
                    if !extra_files.is_empty() {
                        places.push(PlaceChanges {
                            kind: "chat",
                            root: canon_str,
                            files: extra_files,
                        });
                    }
                }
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
