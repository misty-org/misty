use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, LazyLock, Mutex};
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use git2::{Repository, Status, StatusOptions};
use notify::{RecursiveMode, Watcher};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;
use yrs::updates::decoder::Decode;
use yrs::{Doc, GetString, Map, MapRef, OffsetKind, Options, Out, ReadTxn, StateVector, Text, TextPrelim, Transact, Update};

use super::seal::{open_blob, seal_blob, KeyRing};

pub const LIVE_LABEL: &str = "misty live";
const PRESENCE_LABEL: &str = "misty presence";
const MAX_LIVE_FILE: u64 = 1024 * 1024;
const SNAPSHOT_EVERY: u32 = 50;
const SETTLE: Duration = Duration::from_millis(300);
const PRESENCE_FILES: usize = 20;

pub struct LiveDoc {
    doc: Doc,
    files: MapRef,
}

impl Default for LiveDoc {
    fn default() -> Self {
        let doc = Doc::with_options(Options { offset_kind: OffsetKind::Bytes, ..Options::default() });
        let files = doc.get_or_insert_map("files");
        Self { doc, files }
    }
}

fn boundary_prefix(old: &str, new: &str) -> usize {
    let mut at = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(at) || !new.is_char_boundary(at) {
        at -= 1;
    }
    at
}

fn boundary_suffix(old: &str, new: &str, prefix: usize) -> usize {
    let most = old.len().min(new.len()) - prefix;
    let mut at = old.bytes().rev().zip(new.bytes().rev()).take(most).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(old.len() - at) || !new.is_char_boundary(new.len() - at) {
        at -= 1;
    }
    at
}

impl LiveDoc {
    pub fn apply(&self, update: &[u8]) -> Result<(), String> {
        let update = Update::decode_v1(update).map_err(|_| "A live update was damaged.".to_string())?;
        self.doc.transact_mut().apply_update(update).map_err(|_| "A live update couldn't be applied.".to_string())
    }

    pub fn change(&self, changes: &[(String, Option<String>)]) -> Option<Vec<u8>> {
        let before = self.doc.transact().state_vector();
        let mut changed = false;
        {
            let mut txn = self.doc.transact_mut();
            for (path, content) in changes {
                match content {
                    None => {
                        changed |= self.files.remove(&mut txn, path).is_some();
                    }
                    Some(next) => match self.files.get(&txn, path) {
                        Some(Out::YText(text)) => {
                            let old = text.get_string(&txn);
                            if old == *next {
                                continue;
                            }
                            let prefix = boundary_prefix(&old, next);
                            let suffix = boundary_suffix(&old, next, prefix);
                            let gone = old.len() - prefix - suffix;
                            if gone > 0 {
                                text.remove_range(&mut txn, prefix as u32, gone as u32);
                            }
                            let added = &next[prefix..next.len() - suffix];
                            if !added.is_empty() {
                                text.insert(&mut txn, prefix as u32, added);
                            }
                            changed = true;
                        }
                        _ => {
                            self.files.insert(&mut txn, path.as_str(), TextPrelim::new(next.as_str()));
                            changed = true;
                        }
                    },
                }
            }
        }
        changed.then(|| self.doc.transact().encode_diff_v1(&before))
    }

    pub fn files(&self) -> BTreeMap<String, String> {
        let txn = self.doc.transact();
        self.files
            .iter(&txn)
            .filter_map(|(path, value)| match value {
                Out::YText(text) => Some((path.to_string(), text.get_string(&txn))),
                _ => None,
            })
            .collect()
    }

    pub fn snapshot(&self) -> Vec<u8> {
        self.doc.transact().encode_state_as_update_v1(&StateVector::default())
    }
}

pub fn line_ranges(before: &str, after: &str) -> Vec<(usize, usize)> {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let most = old.len().min(new.len()) - prefix;
    let suffix = old.iter().rev().zip(new.iter().rev()).take(most).take_while(|(a, b)| a == b).count();
    if prefix == old.len() && prefix == new.len() {
        return Vec::new();
    }
    vec![(prefix + 1, (old.len() - suffix).max(prefix + 1))]
}

pub fn collide(a: &[(usize, usize)], b: &[(usize, usize)]) -> Vec<usize> {
    let mut lines = Vec::new();
    for (a_start, a_end) in a {
        for (b_start, b_end) in b {
            let start = (*a_start).max(*b_start);
            let end = (*a_end).min(*b_end);
            if start <= end {
                lines.push(start);
            }
        }
    }
    lines.sort_unstable();
    lines.dedup();
    lines
}

struct Branch {
    doc: LiveDoc,
    cursor: i64,
    since_snapshot: u32,
    files: Vec<String>,
}

#[derive(Clone)]
struct Watch {
    account: String,
    project: String,
    branch: String,
}

#[derive(Clone)]
struct Worker {
    agent_id: String,
    agent_name: String,
    working: bool,
}

static BRANCHES: LazyLock<Mutex<HashMap<(String, String, String), Arc<Mutex<Branch>>>>> = LazyLock::new(Default::default);
static WATCHED: LazyLock<Mutex<HashMap<PathBuf, Watch>>> = LazyLock::new(Default::default);
static AT_WORK: LazyLock<Mutex<HashMap<PathBuf, Worker>>> = LazyLock::new(Default::default);

#[derive(Deserialize)]
struct WireUpdate {
    id: i64,
    sealed: String,
}

#[derive(Deserialize)]
struct WireSnapshot {
    covers_id: i64,
    sealed: String,
}

#[derive(Deserialize)]
struct WireState {
    #[serde(default)]
    snapshot: Option<WireSnapshot>,
    #[serde(default)]
    updates: Vec<WireUpdate>,
}

fn base(project: &str, branch: &str) -> String {
    let segment = crate::server_api::segment;
    format!("/projects/{}/live/branches/{}", segment(project), segment(branch))
}

fn block<T>(future: impl std::future::Future<Output = Result<T, crate::server_api::ServerError>>) -> Result<T, String> {
    tauri::async_runtime::block_on(future).map_err(String::from)
}

fn ring(project: &str) -> Result<super::vault::EpochKeys, String> {
    super::service::sync_project_keys(project)?;
    super::service::project_key_ring(project)
}

fn state_of(account: &str, project: &str, branch: &str) -> Arc<Mutex<Branch>> {
    let mut all = BRANCHES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    all.entry((account.to_owned(), project.to_owned(), branch.to_owned()))
        .or_insert_with(|| Arc::new(Mutex::new(Branch { doc: LiveDoc::default(), cursor: 0, since_snapshot: 0, files: Vec::new() })))
        .clone()
}

fn pull_into(server: &crate::server_api::Server, keys: &impl KeyRing, project: &str, branch: &str, state: &mut Branch) -> Result<(), String> {
    let path = format!("{}?since={}", base(project, branch), state.cursor);
    let wire: WireState = block(server.json(Method::GET, &path, None))?;
    let context = branch.as_bytes();
    if let Some(snapshot) = wire.snapshot.filter(|snapshot| snapshot.covers_id > state.cursor) {
        let sealed = STANDARD.decode(snapshot.sealed).map_err(|_| "A live snapshot was damaged.".to_string())?;
        let plain = open_blob(keys, LIVE_LABEL, project, context, &sealed).map_err(|error| error.to_string())?;
        state.doc = LiveDoc::default();
        state.doc.apply(&plain)?;
        state.cursor = snapshot.covers_id;
        state.since_snapshot = 0;
    }
    let from = state.cursor;
    for update in wire.updates.into_iter().filter(|update| update.id > from) {
        let sealed = STANDARD.decode(update.sealed).map_err(|_| "A live update was damaged.".to_string())?;
        let plain = open_blob(keys, LIVE_LABEL, project, context, &sealed).map_err(|error| error.to_string())?;
        state.doc.apply(&plain)?;
        state.cursor = update.id;
        state.since_snapshot += 1;
    }
    Ok(())
}

pub fn pull(project: &str, branch: &str) -> Result<BTreeMap<String, String>, String> {
    let server = crate::server_api::active()?;
    let keys = ring(project)?;
    let shared = state_of(server.account(), project, branch);
    let mut state = shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    pull_into(&server, &keys, project, branch, &mut state)?;
    Ok(state.doc.files())
}

fn tracked_text(repo: &Repository, root: &Path, relative: &str) -> Option<Option<String>> {
    if super::branches::blocked_path(relative).is_some() {
        return None;
    }
    let path = root.join(relative);
    if !file_access::fs::exists(&path) {
        let known = repo.index().ok()?.get_path(Path::new(relative), 0).is_some();
        return known.then_some(None);
    }
    if repo.status_should_ignore(Path::new(relative)).unwrap_or(true) {
        return None;
    }
    let meta = file_access::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_LIVE_FILE {
        return None;
    }
    let bytes = file_access::fs::read(&path).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok().map(Some)
}

fn all_changes(repo: &Repository, root: &Path) -> Vec<(String, Option<String>)> {
    let mut options = StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    let mut paths: Vec<String> = repo
        .index()
        .map(|index| index.iter().filter_map(|entry| String::from_utf8(entry.path).ok()).collect())
        .unwrap_or_default();
    if let Ok(statuses) = repo.statuses(Some(&mut options)) {
        paths.extend(statuses.iter().filter(|entry| entry.status().contains(Status::WT_NEW)).filter_map(|entry| entry.path().map(str::to_owned)));
    }
    paths.sort();
    paths.dedup();
    paths.into_iter().filter_map(|path| tracked_text(repo, root, &path).map(|content| (path, content))).collect()
}

#[derive(Serialize, Deserialize, Clone)]
struct Presence {
    branch: String,
    files: Vec<String>,
    #[serde(default)]
    agent_id: String,
    #[serde(default)]
    agent_name: String,
    #[serde(default)]
    state: String,
}

#[derive(Serialize, Deserialize)]
struct PresenceSheet {
    lines: Vec<Presence>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SealedPresence {
    Sheet(PresenceSheet),
    One(Presence),
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn presence_sheet(account: &str, project: &str) -> PresenceSheet {
    let watched: Vec<(PathBuf, Watch)> = lock(&WATCHED)
        .iter()
        .filter(|(_, watch)| watch.account == account && watch.project == project)
        .map(|(folder, watch)| (folder.clone(), watch.clone()))
        .collect();
    let workers = lock(&AT_WORK).clone();
    let lines = watched
        .into_iter()
        .filter_map(|(folder, watch)| {
            let worker = workers.get(&folder)?;
            let files = lock(&state_of(account, project, &watch.branch)).files.clone();
            Some(Presence {
                branch: watch.branch,
                files,
                agent_id: worker.agent_id.clone(),
                agent_name: worker.agent_name.clone(),
                state: if worker.working { "working" } else { "waiting" }.to_owned(),
            })
        })
        .collect();
    PresenceSheet { lines }
}

fn send_presence(account: &str, project: &str) -> Result<(), String> {
    let server = crate::server_api::active()?;
    if server.account() != account {
        return Ok(());
    }
    let keys = ring(project)?;
    let key = keys.newest().ok_or("This computer has no key for the Project yet.")?;
    let sheet = serde_json::to_vec(&presence_sheet(account, project)).map_err(|error| error.to_string())?;
    let sealed = seal_blob(&key, PRESENCE_LABEL, project, account.as_bytes(), &sheet).map_err(|error| error.to_string())?;
    let path = format!("/projects/{}/live/presence", crate::server_api::segment(project));
    block(server.send(Method::PUT, &path, Some(json!({ "sealed": STANDARD.encode(sealed) }))))
}

fn spawn_presence(folder: &Path) {
    let Some(watch) = lock(&WATCHED).get(folder).cloned() else { return };
    std::thread::spawn(move || {
        let _ = send_presence(&watch.account, &watch.project);
    });
}

pub fn agent_working(folder: &Path, agent_id: &str, agent_name: &str) {
    let folder = folder.to_path_buf();
    let fresh = {
        let mut workers = lock(&AT_WORK);
        let was = workers.get(&folder).map(|worker| worker.working).unwrap_or(false);
        workers.insert(folder.clone(), Worker { agent_id: agent_id.to_owned(), agent_name: agent_name.to_owned(), working: true });
        !was
    };
    if fresh {
        if let Some(watch) = lock(&WATCHED).get(&folder).cloned() {
            lock(&state_of(&watch.account, &watch.project, &watch.branch)).files.clear();
        }
    }
    spawn_presence(&folder);
}

pub fn agent_resting(folder: &Path) {
    let changed = match lock(&AT_WORK).get_mut(folder) {
        Some(worker) if worker.working => {
            worker.working = false;
            true
        }
        _ => false,
    };
    if changed {
        spawn_presence(folder);
    }
}

pub fn reconnected() {
    let watched: Vec<(PathBuf, Watch)> = lock(&WATCHED).iter().map(|(folder, watch)| (folder.clone(), watch.clone())).collect();
    std::thread::spawn(move || {
        let mut told = HashSet::new();
        for (folder, watch) in watched {
            let _ = publish(&watch.account, &watch.project, &watch.branch, &folder, None);
            if told.insert((watch.account.clone(), watch.project.clone())) {
                let _ = send_presence(&watch.account, &watch.project);
            }
        }
    });
}

fn publish(account: &str, project: &str, branch: &str, folder: &Path, touched: Option<Vec<String>>) -> Result<(), String> {
    if branch == super::branches::MAIN {
        return Err("Nobody works on main.".into());
    }
    let server = crate::server_api::active()?;
    if server.account() != account {
        return Ok(());
    }
    let keys = ring(project)?;
    let key = keys.newest().ok_or("This computer has no key for the Project yet.")?;
    let repo = Repository::open(folder).map_err(|error| error.message().to_owned())?;
    if repo.head().ok().and_then(|head| head.shorthand().map(str::to_owned)).as_deref() != Some(branch) {
        return Ok(());
    }
    {
        let shared = state_of(account, project, branch);
        let mut state = lock(&shared);
        if !publish_update(&server, &keys, &key, project, branch, folder, &repo, touched, &mut state)? {
            return Ok(());
        }
    }
    send_presence(account, project)
}

#[allow(clippy::too_many_arguments)]
fn publish_update(
    server: &crate::server_api::Server,
    keys: &super::vault::EpochKeys,
    key: &super::seal::ProjectKey,
    project: &str,
    branch: &str,
    folder: &Path,
    repo: &Repository,
    touched: Option<Vec<String>>,
    state: &mut Branch,
) -> Result<bool, String> {
    pull_into(server, keys, project, branch, state)?;
    let changes = match touched {
        Some(paths) if state.cursor > 0 => paths
            .into_iter()
            .filter_map(|path| tracked_text(repo, folder, &path).map(|content| (path, content)))
            .collect(),
        _ => {
            let mut changes = all_changes(repo, folder);
            let present: HashSet<&str> = changes.iter().map(|(path, _)| path.as_str()).collect();
            let gone: Vec<String> = state.doc.files().into_keys().filter(|path| !present.contains(path.as_str())).collect();
            changes.extend(gone.into_iter().map(|path| (path, None)));
            changes
        }
    };
    let held = state.doc.files();
    let changed: Vec<String> = changes
        .iter()
        .filter(|(path, content)| held.get(path) != content.as_ref())
        .map(|(path, _)| path.clone())
        .collect();
    let Some(update) = state.doc.change(&changes) else { return Ok(false) };
    let sealed = seal_blob(key, LIVE_LABEL, project, branch.as_bytes(), &update).map_err(|error| error.to_string())?;
    let sent: serde_json::Value = match block(server.json(Method::POST, &base(project, branch), Some(json!({ "updates": [STANDARD.encode(sealed)] })))) {
        Ok(sent) => sent,
        Err(error) => {
            *state = Branch { doc: LiveDoc::default(), cursor: 0, since_snapshot: 0, files: std::mem::take(&mut state.files) };
            return Err(error);
        }
    };
    if let Some(id) = sent["id"].as_i64() {
        state.cursor = state.cursor.max(id);
    }
    state.since_snapshot += 1;
    if state.since_snapshot >= SNAPSHOT_EVERY {
        let sealed = seal_blob(key, LIVE_LABEL, project, branch.as_bytes(), &state.doc.snapshot()).map_err(|error| error.to_string())?;
        if block(server.send(Method::PUT, &format!("{}/snapshot", base(project, branch)), Some(json!({ "covers_id": state.cursor, "sealed": STANDARD.encode(sealed) })))).is_ok() {
            state.since_snapshot = 0;
        }
    }
    for path in changed {
        if !state.files.contains(&path) {
            state.files.insert(0, path);
        }
    }
    state.files.truncate(PRESENCE_FILES);
    Ok(true)
}

fn unwatch(folder: &Path) {
    let watch = lock(&WATCHED).remove(folder);
    lock(&AT_WORK).remove(folder);
    if let Some(watch) = watch {
        let _ = send_presence(&watch.account, &watch.project);
    }
}

pub fn watch(account: &str, project: &str, branch: &str, folder: &Path) {
    let folder = folder.to_path_buf();
    {
        let mut watched = lock(&WATCHED);
        if watched.contains_key(&folder) {
            return;
        }
        watched.insert(folder.clone(), Watch { account: account.to_owned(), project: project.to_owned(), branch: branch.to_owned() });
    }
    let (account, project, branch) = (account.to_owned(), project.to_owned(), branch.to_owned());
    std::thread::spawn(move || {
        let (sender, receiver) = mpsc::channel::<notify::Result<notify::Event>>();
        let Ok(mut watcher) = notify::recommended_watcher(sender) else {
            unwatch(&folder);
            return;
        };
        if watcher.watch(&folder, RecursiveMode::Recursive).is_err() {
            unwatch(&folder);
            return;
        }
        let _ = publish(&account, &project, &branch, &folder, None);
        let git = folder.join(".git");
        while let Ok(first) = receiver.recv() {
            let mut touched = BTreeMap::new();
            let mut take = |event: notify::Result<notify::Event>| {
                if let Ok(event) = event {
                    for path in event.paths {
                        if path.starts_with(&git) {
                            continue;
                        }
                        if let Ok(relative) = path.strip_prefix(&folder) {
                            if let Some(relative) = relative.to_str().filter(|relative| !relative.is_empty()) {
                                touched.insert(relative.replace('\\', "/"), ());
                            }
                        }
                    }
                }
            };
            take(first);
            while let Ok(more) = receiver.recv_timeout(SETTLE) {
                take(more);
            }
            if !file_access::fs::is_dir(&folder) {
                break;
            }
            if !touched.is_empty() {
                let _ = publish(&account, &project, &branch, &folder, Some(touched.into_keys().collect()));
            }
        }
        unwatch(&folder);
    });
}

#[derive(Serialize)]
pub struct LiveFile {
    path: String,
    before: Option<String>,
    after: Option<String>,
    conflicts: Vec<LiveConflict>,
}

#[derive(Serialize, Clone)]
pub struct LiveConflict {
    branch: String,
    lines: Vec<usize>,
}

fn main_text(repo: &Repository, path: &str) -> Option<String> {
    let main = repo.find_reference(&format!("{}main", super::sync::REMOTE_PREFIX)).ok()?.peel_to_tree().ok()?;
    let entry = main.get_path(Path::new(path)).ok()?;
    let blob = repo.find_blob(entry.id()).ok()?;
    if blob.size() as u64 > MAX_LIVE_FILE || blob.content().contains(&0) {
        return None;
    }
    String::from_utf8(blob.content().to_vec()).ok()
}

pub fn changes_against_main(repo: &Repository, live: &BTreeMap<String, String>, others: &BTreeMap<String, BTreeMap<String, String>>) -> Vec<LiveFile> {
    let mut paths: Vec<String> = live.keys().cloned().collect();
    if let Ok(tree) = repo.find_reference(&format!("{}main", super::sync::REMOTE_PREFIX)).and_then(|reference| reference.peel_to_tree()) {
        let _ = tree.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
            if entry.kind() == Some(git2::ObjectType::Blob) {
                let path = format!("{dir}{}", entry.name().unwrap_or(""));
                if super::branches::blocked_path(&path).is_none() && !live.contains_key(&path) && !live.is_empty() {
                    paths.push(path);
                }
            }
            git2::TreeWalkResult::Ok
        });
    }
    let mut out = Vec::new();
    for path in paths {
        let before = main_text(repo, &path);
        let after = live.get(&path).cloned();
        if before == after {
            continue;
        }
        let mine = line_ranges(before.as_deref().unwrap_or(""), after.as_deref().unwrap_or(""));
        let conflicts = others
            .iter()
            .filter_map(|(branch, files)| {
                let theirs_after = files.get(&path)?;
                if before.as_ref() == Some(theirs_after) {
                    return None;
                }
                let theirs = line_ranges(before.as_deref().unwrap_or(""), theirs_after);
                let lines = collide(&mine, &theirs);
                (!lines.is_empty()).then(|| LiveConflict { branch: branch.clone(), lines })
            })
            .collect();
        out.push(LiveFile { path, before, after, conflicts });
    }
    out
}

#[derive(Deserialize)]
struct WirePresence {
    user_id: String,
    sealed: String,
    #[serde(default)]
    updated_at: String,
}

#[derive(Deserialize)]
struct WirePresences {
    #[serde(default)]
    presence: Vec<WirePresence>,
}

#[derive(Serialize)]
pub struct PresenceLine {
    user_id: String,
    branch: String,
    files: Vec<String>,
    agent_id: String,
    agent_name: String,
    state: String,
    updated_at: String,
}

fn open_presence(plain: &[u8]) -> Vec<Presence> {
    match serde_json::from_slice::<SealedPresence>(plain) {
        Ok(SealedPresence::Sheet(sheet)) => sheet.lines,
        Ok(SealedPresence::One(line)) => vec![line],
        Err(_) => Vec::new(),
    }
}

pub fn presence(project: &str) -> Result<Vec<PresenceLine>, String> {
    let server = crate::server_api::active()?;
    let keys = ring(project)?;
    let path = format!("/projects/{}/live/presence", crate::server_api::segment(project));
    let wire: WirePresences = block(server.json(Method::GET, &path, None))?;
    let mut lines = Vec::new();
    for entry in wire.presence {
        let Ok(sealed) = STANDARD.decode(&entry.sealed) else { continue };
        let Ok(plain) = open_blob(&keys, PRESENCE_LABEL, project, entry.user_id.as_bytes(), &sealed) else { continue };
        for line in open_presence(&plain) {
            if super::record::branch_owner(&line.branch).is_none() || line.branch == super::branches::MAIN {
                continue;
            }
            let state = if line.state == "waiting" { "waiting" } else { "working" };
            lines.push(PresenceLine {
                user_id: entry.user_id.clone(),
                branch: line.branch,
                files: line.files.into_iter().take(PRESENCE_FILES).collect(),
                agent_id: line.agent_id.chars().take(200).collect(),
                agent_name: line.agent_name.chars().take(80).collect(),
                state: state.to_owned(),
                updated_at: entry.updated_at.clone(),
            });
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_readers_copy_follows_the_owners_edits_exactly() {
        let owner = LiveDoc::default();
        let reader = LiveDoc::default();
        let first = owner.change(&[("a.rs".into(), Some("fn a() {}\n".into())), ("b.md".into(), Some("héllo wörld".into()))]).unwrap();
        reader.apply(&first).unwrap();
        let second = owner.change(&[("a.rs".into(), Some("fn a() {\n    b();\n}\n".into())), ("b.md".into(), Some("héllo, wörld!".into()))]).unwrap();
        reader.apply(&second).unwrap();
        assert!(owner.change(&[("a.rs".into(), Some("fn a() {\n    b();\n}\n".into()))]).is_none());
        let third = owner.change(&[("b.md".into(), None)]).unwrap();
        reader.apply(&third).unwrap();
        assert_eq!(reader.files(), owner.files());
        assert_eq!(reader.files().get("a.rs").map(String::as_str), Some("fn a() {\n    b();\n}\n"));
        assert!(!reader.files().contains_key("b.md"));
        let late = LiveDoc::default();
        late.apply(&owner.snapshot()).unwrap();
        assert_eq!(late.files(), owner.files());
    }

    #[test]
    fn a_coming_conflict_is_where_two_branches_change_the_same_lines() {
        let base = "one\ntwo\nthree\nfour\n";
        let mine = line_ranges(base, "one\nTWO\nthree\nfour\n");
        let theirs = line_ranges(base, "one\ntwo\nthree\nFOUR\n");
        let near = line_ranges(base, "one\n2\nthree\nfour\n");
        assert!(collide(&mine, &theirs).is_empty());
        assert_eq!(collide(&mine, &near), vec![2]);
        assert!(line_ranges(base, base).is_empty());
    }

    #[test]
    fn a_live_update_opens_only_for_its_branch() {
        let key = super::super::seal::ProjectKey::new(1, [2; 32]);
        struct Ring(super::super::seal::ProjectKey);
        impl KeyRing for Ring {
            fn key(&self, epoch: u64) -> Option<super::super::seal::ProjectKey> {
                (epoch == self.0.epoch).then(|| self.0.clone())
            }
        }
        let owner = LiveDoc::default();
        let update = owner.change(&[("a".into(), Some("x".into()))]).unwrap();
        let sealed = seal_blob(&key, LIVE_LABEL, "p", b"matt/one", &update).unwrap();
        let ring = Ring(key);
        assert!(open_blob(&ring, LIVE_LABEL, "p", b"matt/one", &sealed).is_ok());
        assert!(open_blob(&ring, LIVE_LABEL, "p", b"ana/one", &sealed).is_err());
    }
}
