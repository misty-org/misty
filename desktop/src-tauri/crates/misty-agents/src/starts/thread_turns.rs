use crate::starts::run_control::turn_rewind;
use misty_core::clock::now_ms;
use misty_core::storage::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

pub const ROOT: &str = "threads";

pub const TURNS: &str = "turns";

pub const STATE: &str = "state.json";

pub const TURN: &str = "turn.json";

pub const NATIVE_RESUME: &str = "native_resume.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Progress {
    pub current: u64,
    pub last: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FileRecord {
    pub path: String,
    pub before: bool,
    pub after: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TurnRecord {
    pub n: u64,
    pub run_id: String,
    pub account: String,
    pub folder: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub files: Vec<FileRecord>,
    #[serde(default)]
    pub started_ms: i64,
    #[serde(default)]
    pub ended_ms: i64,
    #[serde(default)]
    pub native_turn_id: Option<String>,
    #[serde(default)]
    pub native_message_id: Option<String>,
    #[serde(default)]
    pub reverted_at_ms: Option<i64>,
    #[serde(default)]
    pub reverted_files: Vec<String>,
    #[serde(default)]
    pub reverted_artifacts: Vec<String>,
    #[serde(default)]
    pub engine_rolled_back: bool,
}

/// Deferred native fork or rollback resume parameters kept per conversation so they survive restart.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingNativeResume {
    pub account: String,
    pub engine: String,
    pub folder: String,
    pub session: crate::engine::harness::NativeSession,
    #[serde(default)]
    pub rollback_before_turn: Option<String>,
}

pub fn thread_lock(conversation: &str) -> Arc<tokio::sync::Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(Default::default);
    LOCKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(conversation.to_owned())
        .or_default()
        .clone()
}

/// Held while a thread's turns are read and written. `misty-agents` begins a turn and the app ends it and takes it back,
/// so the lock is between both programs.
pub struct HeldThread {
    _here: tokio::sync::OwnedMutexGuard<()>,
    _between: Option<std::fs::File>,
}

pub async fn hold(db: &Store, conversation: &str) -> HeldThread {
    let here = thread_lock(conversation).lock_owned().await;
    // A thread without a folder has no turns to guard.
    let dir = thread_dir(db, conversation)
        .ok()
        .filter(|dir| misty_core::files::fs::is_dir(dir));
    let between = match dir {
        Some(dir) => tokio::task::spawn_blocking(move || {
            misty_core::project::run_snapshots::lock_between_programs(&dir)
        })
        .await
        .ok()
        .flatten(),
        None => None,
    };
    HeldThread {
        _here: here,
        _between: between,
    }
}

pub fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub fn data_dir(db: &Store) -> Option<PathBuf> {
    db.path().parent()?.parent().map(Path::to_path_buf)
}

pub fn root(db: &Store) -> Option<PathBuf> {
    data_dir(db).map(|data| data.join(ROOT))
}

pub fn thread_dir(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    let root = root(db).ok_or("Misty couldn't find its data folder.")?;
    Ok(root.join(super::chat_folder::folder_name(conversation)?))
}

pub fn turns_dir(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    Ok(thread_dir(db, conversation)?.join(TURNS))
}

pub fn read_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    misty_core::files::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        misty_core::files::fs::create_dir_all(parent).map_err(text)?;
    }
    let bytes = serde_json::to_vec(value).map_err(text)?;
    let partial = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    misty_core::files::fs::write(&partial, bytes).map_err(text)?;
    misty_core::files::fs::rename(&partial, path).map_err(text)
}

pub fn progress(dir: &Path) -> Progress {
    read_json(&dir.join(STATE))
}

pub fn folders_match(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let ca = misty_core::files::fs::canonicalize(Path::new(a)).unwrap_or_else(|_| PathBuf::from(a));
    let cb = misty_core::files::fs::canonicalize(Path::new(b)).unwrap_or_else(|_| PathBuf::from(b));
    ca == cb
}

pub fn write_pending_resume(
    db: &Store,
    conversation: &str,
    pending: &PendingNativeResume,
) -> Result<(), String> {
    let path = thread_dir(db, conversation)?.join(NATIVE_RESUME);
    write_json(&path, pending)
}

pub fn peek_pending_resume(
    db: &Store,
    account: &str,
    conversation: &str,
    engine: &str,
    folder: &str,
) -> Option<PendingNativeResume> {
    let path = thread_dir(db, conversation).ok()?.join(NATIVE_RESUME);
    let bytes = misty_core::files::fs::read(&path).ok()?;
    let pending: PendingNativeResume = serde_json::from_slice(&bytes).ok()?;
    if pending.account != account || pending.engine != engine {
        return None;
    }
    if !pending.folder.is_empty() && !folders_match(&pending.folder, folder) {
        return None;
    }
    Some(pending)
}

pub fn clear_pending_resume(db: &Store, conversation: &str) {
    if let Ok(dir) = thread_dir(db, conversation) {
        let _ = misty_core::files::fs::remove_file(dir.join(NATIVE_RESUME));
    }
}

/// Opens the record of a turn. `kept` is a folder as it was just kept, so the same one isn't gone through twice.
pub async fn begin(
    db: &Store,
    run_id: &str,
    account: &str,
    conversation: &str,
    folder: &Path,
    kept: Option<(PathBuf, String)>,
) {
    if conversation.is_empty() || super::chat_folder::folder_name(conversation).is_err() {
        return;
    }
    let Ok(dir) = turns_dir(db, conversation) else {
        return;
    };
    if misty_core::files::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let _held = hold(db, conversation).await;
    let before = match kept {
        Some((of, id)) if of == folder => Some(id),
        _ => {
            let (own, folder) = (db.clone(), folder.to_path_buf());
            tokio::task::spawn_blocking(move || turn_rewind::snapshot_of(&own, &folder).ok())
                .await
                .ok()
                .flatten()
                .map(|(_, id)| id.to_string())
        }
    };
    let (run, account, folder) = (
        run_id.to_owned(),
        account.to_owned(),
        folder.to_string_lossy().into_owned(),
    );
    let opened = tokio::task::spawn_blocking(move || -> Result<u64, String> {
        let mut state = progress(&dir);
        for dropped in state.current + 1..=state.last {
            let _ = misty_core::files::fs::remove_dir_all(dir.join(dropped.to_string()));
        }
        // A turn that had to wait again after it was made ready is still the same turn.
        let newest: TurnRecord = read_json(&dir.join(state.current.to_string()).join(TURN));
        let n = if newest.run_id == run {
            state.current
        } else {
            state.current + 1
        };
        let turn_dir = dir.join(n.to_string());
        let _ = misty_core::files::fs::remove_dir_all(&turn_dir);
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
    if let Ok(Err(why)) = opened {
        tracing::warn!(%why, "what was there before a turn couldn't be kept");
    }
}
