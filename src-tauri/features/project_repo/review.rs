use std::path::{Component, Path, PathBuf};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use git2::{ApplyLocation, ApplyOptions, Delta, Diff, DiffFormat, DiffOptions, FileMode, Patch, Repository, Tree};
use reqwest::Method;
use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::branches::MAIN;
use super::record::{branch_owner, valid_branch_name, valid_username};
use super::repo_commands::{clone_of, ctx, fetch, person_window, Ctx};
use super::seal::{open_with, seal_with, KeyRing, ProjectKey};
use super::sync::REMOTE_PREFIX;

pub const POINTER_HEADER: &str = "misty-artifact v1";
const MAX_POINTER: u64 = 512;
pub const COMMENT_MAGIC: &[u8; 4] = b"MSC1";
pub const COMMENT_LABEL: &str = "misty comment";
const MAX_COMMENT_CHARS: usize = 4000;
const MAX_COMMENT_PATH: usize = 1000;

fn message(error: git2::Error) -> String {
    error.message().to_owned()
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Pointer {
    pub id: String,
    pub version: u64,
}

pub fn parse_pointer(bytes: &[u8]) -> Option<Pointer> {
    if bytes.len() as u64 > MAX_POINTER {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines();
    if lines.next()? != POINTER_HEADER {
        return None;
    }
    let id = lines.next()?.strip_prefix("id ")?;
    let version = lines.next()?.strip_prefix("version ")?.parse::<u64>().ok()?;
    if lines.any(|line| !line.trim().is_empty()) {
        return None;
    }
    let good_id = (1..=100).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    (good_id && version >= 1).then(|| Pointer { id: id.to_owned(), version })
}

pub fn pointer_text(pointer: &Pointer) -> String {
    format!("{POINTER_HEADER}\nid {}\nversion {}\n", pointer.id, pointer.version)
}

pub const POINTER_FOLDER: &str = "artifacts";
pub const POINTER_EXTENSION: &str = "misty-artifact";

fn pointer_stem(name: &str) -> String {
    let mut stem = String::new();
    for c in name.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            stem.push(c);
        } else if !stem.ends_with('-') {
            stem.push('-');
        }
    }
    let stem: String = stem.trim_matches(|c| c == '-' || c == '.').chars().take(80).collect();
    if stem.is_empty() {
        "artifact".into()
    } else {
        stem
    }
}

pub fn write_pointer(folder: &Path, name: &str, pointer: &Pointer) -> Result<PathBuf, String> {
    let text = pointer_text(pointer);
    if parse_pointer(text.as_bytes()).as_ref() != Some(pointer) {
        return Err("That artifact can't be pointed at.".into());
    }
    let dir = folder.join(POINTER_FOLDER);
    match file_access::fs::symlink_metadata(&dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(format!("{POINTER_FOLDER} in the branch's folder isn't a folder.")),
        Err(_) => file_access::fs::create_dir_all(&dir).map_err(|error| error.to_string())?,
    }
    let stem = pointer_stem(name);
    for n in 1..=100 {
        let file = if n == 1 { format!("{stem}.{POINTER_EXTENSION}") } else { format!("{stem}-{n}.{POINTER_EXTENSION}") };
        let target = dir.join(file);
        let free = match file_access::fs::symlink_metadata(&target) {
            Err(_) => true,
            Ok(meta) if meta.is_file() && meta.len() <= MAX_POINTER => file_access::fs::read(&target)
                .ok()
                .and_then(|bytes| parse_pointer(&bytes))
                .is_some_and(|found| found.id == pointer.id),
            Ok(_) => false,
        };
        if free {
            file_access::fs::write(&target, text.as_bytes()).map_err(|error| error.to_string())?;
            return Ok(target);
        }
    }
    Err("Every pointer name for that artifact is taken.".into())
}

pub fn point_chat_branch(store: &database::store::Store, account: &str, conversation: &str, name: &str, pointer: &Pointer) -> Option<Result<PathBuf, String>> {
    let found = super::branches::chat_branch(store, account, conversation)?;
    let folder = PathBuf::from(&found.folder);
    if found.branch == MAIN || !on_branch(&folder, &found.branch) {
        return Some(Err("This chat's folder isn't on its branch.".into()));
    }
    Some(write_pointer(&folder, name, pointer))
}

#[derive(Serialize, Debug)]
pub struct PointerFile {
    path: String,
    id: String,
    version: u64,
}

#[derive(Serialize, Debug)]
pub struct BranchDiff {
    patch: String,
    working: bool,
    pointers: Vec<PointerFile>,
}

fn safe_relative(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= MAX_COMMENT_PATH
        && !path.contains('\0')
        && !path.contains('\\')
        && Path::new(path).components().all(|part| matches!(part, Component::Normal(_)))
}

fn base_tree<'r>(repo: &'r Repository, head: git2::Oid, base: &str) -> Result<Option<Tree<'r>>, String> {
    let Some(base) = repo.find_reference(&format!("{REMOTE_PREFIX}{base}")).ok().and_then(|reference| reference.target()) else {
        return Ok(None);
    };
    let fork = repo.merge_base(base, head).map_err(message)?;
    repo.find_commit(fork).and_then(|commit| commit.tree()).map(Some).map_err(message)
}

fn working_diff<'r>(repo: &'r Repository, base: Option<&Tree<'r>>, path: Option<&str>, context: u32) -> Result<Diff<'r>, String> {
    let mut options = DiffOptions::new();
    options
        .context_lines(context)
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .show_untracked_content(true);
    if let Some(path) = path {
        options.pathspec(path).disable_pathspec_match(true);
    }
    repo.diff_tree_to_workdir_with_index(base, Some(&mut options)).map_err(message)
}

fn patch_text(diff: &Diff<'_>) -> Result<String, String> {
    let mut patch = String::new();
    diff.print(DiffFormat::Patch, |_, _, line| {
        if matches!(line.origin(), '+' | '-' | ' ') {
            patch.push(line.origin());
        }
        patch.push_str(&String::from_utf8_lossy(line.content()));
        true
    })
    .map_err(message)?;
    Ok(patch)
}

fn pointers(repo: &Repository, diff: &Diff<'_>, workdir: Option<&Path>) -> Vec<PointerFile> {
    let mut found = Vec::new();
    for delta in diff.deltas() {
        if matches!(delta.status(), Delta::Deleted | Delta::Ignored | Delta::Unreadable) {
            continue;
        }
        let file = delta.new_file();
        if file.mode() == FileMode::Link || file.mode() == FileMode::Commit {
            continue;
        }
        let Some(path) = file.path().and_then(Path::to_str) else { continue };
        let bytes = match workdir {
            Some(dir) => {
                let target = dir.join(path);
                match file_access::fs::symlink_metadata(&target) {
                    Ok(meta) if meta.is_file() && meta.len() <= MAX_POINTER => file_access::fs::read(&target).ok(),
                    _ => None,
                }
            }
            None => repo
                .find_blob(file.id())
                .ok()
                .filter(|blob| blob.size() as u64 <= MAX_POINTER)
                .map(|blob| blob.content().to_vec()),
        };
        if let Some(pointer) = bytes.as_deref().and_then(parse_pointer) {
            found.push(PointerFile { path: path.to_owned(), id: pointer.id, version: pointer.version });
        }
    }
    found
}

fn on_branch(folder: &Path, branch: &str) -> bool {
    let Ok(repo) = Repository::open(folder) else { return false };
    let Ok(head) = repo.head() else { return false };
    head.is_branch() && head.name() == Some(format!("refs/heads/{branch}").as_str())
}

fn own_branch(branch: &str, username: &str) -> bool {
    branch != MAIN && valid_branch_name(branch) && valid_username(username) && branch_owner(branch) == Some(username)
}

pub(super) fn own_folder(ctx: &Ctx, project_id: &str, clone: &Path, branch: &str, username: &str) -> Result<PathBuf, String> {
    if !own_branch(branch, username) {
        return Err("Only your own branches change here.".into());
    }
    let connection = ctx.store.connect().map_err(|error| error.to_string())?;
    let mut statement = connection
        .prepare("SELECT folder FROM project_chat_branches WHERE account = ?1 AND project_id = ?2 AND branch = ?3")
        .map_err(|error| error.to_string())?;
    let folders: Vec<PathBuf> = statement
        .query_map(params![ctx.account, project_id, branch], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .flatten()
        .map(PathBuf::from)
        .collect();
    folders
        .into_iter()
        .chain(std::iter::once(clone.to_path_buf()))
        .find(|folder| on_branch(folder, branch))
        .ok_or_else(|| "Your branch isn't open in a folder on this computer.".into())
}

pub(super) fn branch_diff(ctx: &Ctx, project_id: &str, clone: &Path, branch: &str, base: Option<&str>, username: Option<&str>) -> Result<BranchDiff, String> {
    let base_name = base.unwrap_or(MAIN);
    if let Some(username) = username.filter(|username| own_branch(branch, username)) {
        if let Ok(folder) = own_folder(ctx, project_id, clone, branch, username) {
            let repo = Repository::open(&folder).map_err(message)?;
            let head = repo.head().and_then(|head| head.peel_to_commit()).map_err(message)?.id();
            let tree = base_tree(&repo, head, base_name)?;
            let diff = working_diff(&repo, tree.as_ref(), None, 3)?;
            let workdir = repo.workdir().map(Path::to_path_buf);
            return Ok(BranchDiff { patch: patch_text(&diff)?, working: true, pointers: pointers(&repo, &diff, workdir.as_deref()) });
        }
    }
    let repo = Repository::open(clone).map_err(message)?;
    let head = repo
        .find_reference(&format!("{REMOTE_PREFIX}{branch}"))
        .and_then(|reference| reference.peel_to_commit())
        .map_err(message)?;
    let tree = base_tree(&repo, head.id(), base_name)?;
    let to = head.tree().map_err(message)?;
    let mut options = DiffOptions::new();
    options.context_lines(3);
    let diff = repo.diff_tree_to_tree(tree.as_ref(), Some(&to), Some(&mut options)).map_err(message)?;
    Ok(BranchDiff { patch: patch_text(&diff)?, working: false, pointers: pointers(&repo, &diff, None) })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HunkAction {
    Accept,
    Revert,
}

struct Chosen {
    status: Delta,
    new_start: usize,
    new_lines: usize,
    old_bytes: Vec<u8>,
    new_bytes: Vec<u8>,
}

fn chosen_hunk(diff: &Diff<'_>, path: &str, hunk: usize) -> Result<Chosen, String> {
    let index = diff
        .deltas()
        .position(|delta| {
            delta.new_file().path().and_then(Path::to_str) == Some(path) || delta.old_file().path().and_then(Path::to_str) == Some(path)
        })
        .ok_or("That change isn't there anymore. Look at the branch again.")?;
    let delta = diff.get_delta(index).ok_or("That change isn't there anymore. Look at the branch again.")?;
    if delta.new_file().mode() == FileMode::Link || delta.old_file().mode() == FileMode::Link || delta.new_file().mode() == FileMode::Commit {
        return Err("Links and submodules change only as a whole.".into());
    }
    let patch = Patch::from_diff(diff, index).map_err(message)?.ok_or("A binary file changes only as a whole.")?;
    if hunk >= patch.num_hunks() {
        return Err("That change isn't there anymore. Look at the branch again.".into());
    }
    let (found, lines) = patch.hunk(hunk).map_err(message)?;
    let mut chosen = Chosen {
        status: delta.status(),
        new_start: found.new_start() as usize,
        new_lines: found.new_lines() as usize,
        old_bytes: Vec::new(),
        new_bytes: Vec::new(),
    };
    for at in 0..lines {
        let line = patch.line_in_hunk(hunk, at).map_err(message)?;
        match line.origin() {
            ' ' => {
                chosen.old_bytes.extend_from_slice(line.content());
                chosen.new_bytes.extend_from_slice(line.content());
            }
            '-' => chosen.old_bytes.extend_from_slice(line.content()),
            '+' => chosen.new_bytes.extend_from_slice(line.content()),
            _ => {}
        }
    }
    Ok(chosen)
}

fn inside(workdir: &Path, path: &str) -> Result<PathBuf, String> {
    if !safe_relative(path) {
        return Err("That file isn't in the branch's folder.".into());
    }
    let target = workdir.join(path);
    let root = file_access::fs::canonicalize(workdir).map_err(|error| error.to_string())?;
    let mut parent = target.parent().map(Path::to_path_buf).unwrap_or_else(|| workdir.to_path_buf());
    while !file_access::fs::exists(&parent) {
        parent = parent.parent().map(Path::to_path_buf).ok_or("That file isn't in the branch's folder.")?;
    }
    let real_parent = file_access::fs::canonicalize(&parent).map_err(|error| error.to_string())?;
    if !real_parent.starts_with(&root) {
        return Err("That file isn't in the branch's folder.".into());
    }
    if let Ok(meta) = file_access::fs::symlink_metadata(&target) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("Only plain files change by hunk.".into());
        }
    }
    Ok(target)
}

fn revert(repo: &Repository, workdir: &Path, path: &str, chosen: &Chosen) -> Result<(), String> {
    let target = inside(workdir, path)?;
    let current = if file_access::fs::exists(&target) {
        file_access::fs::read(&target).map_err(|error| error.to_string())?
    } else {
        Vec::new()
    };
    let lines: Vec<&[u8]> = current.split_inclusive(|byte| *byte == b'\n').collect();
    let start = if chosen.new_lines == 0 { chosen.new_start } else { chosen.new_start.saturating_sub(1) };
    let end = start + chosen.new_lines;
    if end > lines.len() || lines[start..end].concat() != chosen.new_bytes {
        return Err("The file changed since you looked. Look at the branch again.".into());
    }
    let mut next = lines[..start].concat();
    next.extend_from_slice(&chosen.old_bytes);
    next.extend_from_slice(&lines[end..].concat());
    let was_new = matches!(chosen.status, Delta::Added | Delta::Untracked);
    if was_new && next.is_empty() {
        crate::project::files::move_to_trash(&target).map_err(|error| error.to_string())?;
        if chosen.status == Delta::Added {
            let mut index = repo.index().map_err(message)?;
            index.remove_path(Path::new(path)).map_err(message)?;
            index.write().map_err(message)?;
        }
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        file_access::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    file_access::fs::write(&target, next).map_err(|error| error.to_string())
}

fn overlaps(a_start: usize, a_lines: usize, b_start: usize, b_lines: usize) -> bool {
    let a_end = a_start + a_lines.max(1);
    let b_end = b_start + b_lines.max(1);
    a_start < b_end && b_start < a_end
}

fn accept(repo: &Repository, path: &str, chosen: &Chosen) -> Result<(), String> {
    if !safe_relative(path) {
        return Err("That file isn't in the branch's folder.".into());
    }
    let mut options = DiffOptions::new();
    options
        .context_lines(0)
        .interhunk_lines(0)
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .show_untracked_content(true)
        .pathspec(path)
        .disable_pathspec_match(true);
    let staged = repo.diff_index_to_workdir(None, Some(&mut options)).map_err(message)?;
    let Some(index_at) = staged
        .deltas()
        .position(|delta| delta.new_file().path().and_then(Path::to_str) == Some(path) || delta.old_file().path().and_then(Path::to_str) == Some(path))
    else {
        return Ok(());
    };
    let delta = staged.get_delta(index_at).ok_or("That change isn't there anymore.")?;
    let mut index = repo.index().map_err(message)?;
    match delta.status() {
        Delta::Untracked => {
            index.add_path(Path::new(path)).map_err(message)?;
            return index.write().map_err(message);
        }
        Delta::Deleted => {
            index.remove_path(Path::new(path)).map_err(message)?;
            return index.write().map_err(message);
        }
        _ => {}
    }
    let patch = Patch::from_diff(&staged, index_at).map_err(message)?.ok_or("A binary file changes only as a whole.")?;
    let mut wanted = Vec::new();
    for at in 0..patch.num_hunks() {
        let (hunk, _) = patch.hunk(at).map_err(message)?;
        if overlaps(chosen.new_start, chosen.new_lines, hunk.new_start() as usize, hunk.new_lines() as usize) {
            wanted.push(at);
        }
    }
    if wanted.is_empty() {
        return Ok(());
    }
    let mut seen = 0usize;
    let mut apply = ApplyOptions::new();
    apply.hunk_callback(move |_| {
        let take = wanted.contains(&seen);
        seen += 1;
        take
    });
    repo.apply(&staged, ApplyLocation::Index, Some(&mut apply)).map_err(message)
}

pub fn act_on_hunk(folder: &Path, base: &str, path: &str, hunk: usize, action: HunkAction) -> Result<(), String> {
    if !safe_relative(path) {
        return Err("That file isn't in the branch's folder.".into());
    }
    let repo = Repository::open(folder).map_err(message)?;
    let workdir = repo.workdir().ok_or("This branch has no working folder.")?.to_path_buf();
    let head = repo.head().and_then(|head| head.peel_to_commit()).map_err(message)?.id();
    let tree = base_tree(&repo, head, base)?;
    let diff = working_diff(&repo, tree.as_ref(), Some(path), 3)?;
    let chosen = chosen_hunk(&diff, path, hunk)?;
    match action {
        HunkAction::Revert => revert(&repo, &workdir, path, &chosen),
        HunkAction::Accept => accept(&repo, path, &chosen),
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn project_repo_hunk(
    webview: tauri::Webview,
    project_id: String,
    branch: String,
    path: String,
    hunk: usize,
    action: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let action = match action.as_str() {
        "accept" => HunkAction::Accept,
        "revert" => HunkAction::Revert,
        _ => return Err("A hunk is accepted or reverted.".into()),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let username = ctx.username()?;
        let (clone, _) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let folder = own_folder(&ctx, &project_id, &clone, &branch, &username)?;
        act_on_hunk(&folder, MAIN, &path, hunk, action)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CommentPlain {
    pub path: String,
    pub side: String,
    pub line: u32,
    pub text: String,
}

impl CommentPlain {
    fn valid(&self) -> bool {
        safe_relative(&self.path)
            && matches!(self.side.as_str(), "old" | "new")
            && (1..=10_000_000).contains(&self.line)
            && !self.text.trim().is_empty()
            && self.text.chars().count() <= MAX_COMMENT_CHARS
    }

    fn same_place(&self, other: &Self) -> bool {
        self.path == other.path && self.side == other.side && self.line == other.line
    }
}

fn comment_context(branch: &str, reply_to: Option<i64>) -> Vec<u8> {
    format!("{branch}\n{}", reply_to.map(|id| id.to_string()).unwrap_or_default()).into_bytes()
}

pub fn seal_comment(key: &ProjectKey, project_id: &str, branch: &str, reply_to: Option<i64>, plain: &CommentPlain) -> Result<Vec<u8>, String> {
    if !plain.valid() {
        return Err("That comment can't be kept.".into());
    }
    let bytes = serde_json::to_vec(plain).map_err(|error| error.to_string())?;
    seal_with(COMMENT_MAGIC, key, COMMENT_LABEL, project_id, &comment_context(branch, reply_to), &bytes).map_err(|error| error.to_string())
}

pub fn open_comment(keys: &impl KeyRing, project_id: &str, branch: &str, reply_to: Option<i64>, sealed: &[u8]) -> Option<CommentPlain> {
    let plain = open_with(COMMENT_MAGIC, keys, COMMENT_LABEL, project_id, &comment_context(branch, reply_to), sealed).ok()?;
    let plain: CommentPlain = serde_json::from_slice(&plain).ok()?;
    plain.valid().then_some(plain)
}

#[derive(Deserialize)]
struct WireComment {
    id: i64,
    #[serde(default)]
    reply_to: Option<i64>,
    author_user_id: String,
    sealed: String,
    #[serde(default)]
    created_at: String,
}

#[derive(Deserialize)]
struct WireComments {
    #[serde(default)]
    comments: Vec<WireComment>,
}

#[derive(Serialize, Debug)]
pub struct CommentView {
    id: i64,
    reply_to: Option<i64>,
    author: String,
    path: String,
    side: String,
    line: u32,
    text: String,
    created_at: String,
}

fn comments_path(project_id: &str) -> String {
    format!("/projects/{}/comments", crate::server_api::segment(project_id))
}

fn key_ring(project_id: &str) -> Result<super::vault::EpochKeys, String> {
    super::service::sync_project_keys(project_id)?;
    super::service::project_key_ring(project_id)
}

pub fn open_comments(keys: &impl KeyRing, project_id: &str, branch: &str, listed: Vec<(i64, Option<i64>, String, Vec<u8>, String)>) -> Vec<CommentView> {
    let mut starts: Vec<(i64, CommentPlain)> = Vec::new();
    let mut out = Vec::new();
    for (id, reply_to, author, sealed, created_at) in listed {
        let Some(plain) = open_comment(keys, project_id, branch, reply_to, &sealed) else { continue };
        match reply_to {
            None => starts.push((id, plain.clone())),
            Some(parent) => {
                if !starts.iter().any(|(start, anchor)| *start == parent && anchor.same_place(&plain)) {
                    continue;
                }
            }
        }
        out.push(CommentView {
            id,
            reply_to,
            author,
            path: plain.path,
            side: plain.side,
            line: plain.line,
            text: plain.text,
            created_at,
        });
    }
    out
}

#[tauri::command]
pub async fn project_comments_list(webview: tauri::Webview, project_id: String, branch: String) -> Result<Vec<CommentView>, String> {
    person_window(&webview)?;
    if !valid_branch_name(&branch) {
        return Err("That branch isn't in the Project.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let path = format!("{}?branch={}", comments_path(&project_id), crate::server_api::segment(&branch));
        let listed: WireComments = tauri::async_runtime::block_on(ctx.server.json(Method::GET, &path, None)).map_err(String::from)?;
        let keys = key_ring(&project_id)?;
        let listed = listed
            .comments
            .into_iter()
            .filter_map(|wire| Some((wire.id, wire.reply_to, wire.author_user_id, STANDARD.decode(wire.sealed).ok()?, wire.created_at)))
            .collect();
        Ok(open_comments(&keys, &project_id, &branch, listed))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn project_comment_add(
    webview: tauri::Webview,
    project_id: String,
    branch: String,
    path: String,
    side: String,
    line: u32,
    text: String,
    reply_to: Option<i64>,
) -> Result<(), String> {
    person_window(&webview)?;
    if !valid_branch_name(&branch) {
        return Err("That branch isn't in the Project.".into());
    }
    let plain = CommentPlain { path, side, line, text: text.trim().to_owned() };
    if !plain.valid() {
        return Err("That comment can't be kept.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let keys = key_ring(&project_id)?;
        let key = keys.newest().ok_or("This computer has no key for the Project yet.")?;
        let sealed = seal_comment(&key, &project_id, &branch, reply_to, &plain)?;
        let body = serde_json::json!({ "branch": branch, "reply_to": reply_to, "sealed": STANDARD.encode(sealed) });
        tauri::async_runtime::block_on(ctx.server.send(Method::POST, &comments_path(&project_id), Some(body))).map_err(String::from)
    })
    .await
    .map_err(|error| error.to_string())?
}

pub fn check_mirror_url(raw: &str) -> Result<url::Url, String> {
    let refused = || "The mirror's address must be an https address with no sign-in in it.".to_string();
    let parsed = url::Url::parse(raw.trim()).map_err(|_| refused())?;
    let fine = parsed.scheme() == "https"
        && parsed.host_str().is_some_and(|host| !host.is_empty())
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.query().is_none()
        && parsed.fragment().is_none()
        && !parsed.path().trim_matches('/').is_empty();
    fine.then_some(parsed).ok_or_else(refused)
}

#[derive(Deserialize)]
struct Rules {
    #[serde(default)]
    mirror_url: String,
}

fn linked_mirror(ctx: &Ctx, space_id: &str, project_id: &str) -> Result<url::Url, String> {
    let segment = crate::server_api::segment;
    let path = format!("/spaces/{}/projects/{}/rules", segment(space_id), segment(project_id));
    let rules: Rules = tauri::async_runtime::block_on(ctx.server.json(Method::GET, &path, None)).map_err(String::from)?;
    if rules.mirror_url.trim().is_empty() {
        return Err("This Project has no mirror linked.".into());
    }
    check_mirror_url(&rules.mirror_url)
}

pub fn push_mirror(repo: &Repository, mirror: &url::Url, branch: &str) -> Result<(), String> {
    if branch != MAIN && !valid_branch_name(branch) {
        return Err("That branch isn't in the Project.".into());
    }
    let source = format!("{REMOTE_PREFIX}{branch}");
    repo.find_reference(&source).map_err(|_| "That branch isn't in the Project yet.".to_string())?;
    let config = repo.config().map_err(message)?;
    let mut remote = repo.remote_anonymous(mirror.as_str()).map_err(message)?;
    let mut refused: Option<String> = None;
    {
        let mut tries = 0;
        let mut callbacks = git2::RemoteCallbacks::new();
        callbacks.credentials(move |url, username, allowed| {
            tries += 1;
            if tries > 3 {
                return Err(git2::Error::from_str("The mirror refused your Git sign-in."));
            }
            if allowed.contains(git2::CredentialType::USER_PASS_PLAINTEXT) {
                return git2::Cred::credential_helper(&config, url, username);
            }
            if allowed.contains(git2::CredentialType::DEFAULT) {
                return git2::Cred::default();
            }
            Err(git2::Error::from_str("This computer has no Git sign-in for the mirror."))
        });
        callbacks.push_update_reference(|_, status| {
            if let Some(status) = status {
                refused = Some(status.to_owned());
            }
            Ok(())
        });
        let mut proxy = git2::ProxyOptions::new();
        proxy.auto();
        let mut options = git2::PushOptions::new();
        options.remote_callbacks(callbacks);
        options.proxy_options(proxy);
        remote
            .push(&[format!("{source}:refs/heads/{branch}")], Some(&mut options))
            .map_err(|error| format!("Couldn't push to the mirror: {}", error.message()))?;
    }
    match refused {
        Some(why) => Err(format!("The mirror refused {branch}: {why}")),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn project_mirror_push(webview: tauri::Webview, space_id: String, project_id: String, branch: String) -> Result<(), String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        if branch != MAIN && !own_branch(&branch, &ctx.username()?) {
            return Err("Push main or a branch of yours to the mirror.".into());
        }
        let mirror = linked_mirror(&ctx, &space_id, &project_id)?;
        let (path, cursor) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        fetch(&ctx, &project_id, &path, cursor)?;
        let repo = Repository::open(&path).map_err(message)?;
        push_mirror(&repo, &mirror, &branch)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ring(ProjectKey);

    impl KeyRing for Ring {
        fn key(&self, epoch: u64) -> Option<ProjectKey> {
            (epoch == self.0.epoch).then(|| self.0.clone())
        }
    }

    #[test]
    fn a_saved_artifact_leaves_a_pointer_without_overwriting_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let first = Pointer { id: "art_1".into(), version: 1 };
        let path = write_pointer(dir.path(), "Launch Film.mp4", &first).unwrap();
        assert_eq!(path, dir.path().join("artifacts/launch-film.mp4.misty-artifact"));
        let next = Pointer { id: "art_1".into(), version: 2 };
        assert_eq!(write_pointer(dir.path(), "Launch Film.mp4", &next).unwrap(), path);
        assert_eq!(parse_pointer(&std::fs::read(&path).unwrap()), Some(next));
        let other = Pointer { id: "art_2".into(), version: 1 };
        let beside = write_pointer(dir.path(), "Launch Film.mp4", &other).unwrap();
        assert_eq!(beside, dir.path().join("artifacts/launch-film.mp4-2.misty-artifact"));
        std::fs::write(dir.path().join("artifacts/notes.misty-artifact"), b"mine").unwrap();
        let kept = write_pointer(dir.path(), "notes", &Pointer { id: "art_3".into(), version: 1 }).unwrap();
        assert_eq!(kept, dir.path().join("artifacts/notes-2.misty-artifact"));
        assert_eq!(std::fs::read(dir.path().join("artifacts/notes.misty-artifact")).unwrap(), b"mine");
        assert!(std::fs::read(&kept).unwrap().len() <= 512);
        assert!(write_pointer(dir.path(), "x", &Pointer { id: "../x".into(), version: 1 }).is_err());
    }

    #[test]
    fn a_pointer_names_one_artifact_version_and_nothing_else() {
        let pointer = Pointer { id: "art_1f2e".into(), version: 3 };
        assert_eq!(parse_pointer(pointer_text(&pointer).as_bytes()), Some(pointer));
        assert_eq!(parse_pointer(b"misty-artifact v1\r\nid art_x\r\nversion 2\r\n"), Some(Pointer { id: "art_x".into(), version: 2 }));
        assert!(parse_pointer(b"misty-artifact v1\nid art_x\nversion 0\n").is_none());
        assert!(parse_pointer(b"misty-artifact v1\nid ../x\nversion 1\n").is_none());
        assert!(parse_pointer(b"misty-artifact v1\nid art_x\nversion 1\nmore\n").is_none());
        assert!(parse_pointer(b"fn main() {}\n").is_none());
    }

    #[test]
    fn a_comment_opens_only_on_its_own_branch_and_thread() {
        let key = ProjectKey::new(3, [4; 32]);
        let ring = Ring(key.clone());
        let plain = CommentPlain { path: "src/a.rs".into(), side: "new".into(), line: 4, text: "why this?".into() };
        let sealed = seal_comment(&key, "p1", "ana/b1", None, &plain).unwrap();
        assert_eq!(&sealed[..4], COMMENT_MAGIC);
        assert!(!String::from_utf8_lossy(&sealed).contains("why"));
        assert!(!String::from_utf8_lossy(&sealed).contains("src/a.rs"));
        assert_eq!(open_comment(&ring, "p1", "ana/b1", None, &sealed), Some(plain.clone()));
        assert!(open_comment(&ring, "p1", "ana/b2", None, &sealed).is_none());
        assert!(open_comment(&ring, "p2", "ana/b1", None, &sealed).is_none());
        assert!(open_comment(&ring, "p1", "ana/b1", Some(7), &sealed).is_none());
        let reply = CommentPlain { text: "because".into(), ..plain.clone() };
        let sealed_reply = seal_comment(&key, "p1", "ana/b1", Some(7), &reply).unwrap();
        let elsewhere = CommentPlain { line: 9, ..reply.clone() };
        let sealed_elsewhere = seal_comment(&key, "p1", "ana/b1", Some(7), &elsewhere).unwrap();
        let opened = open_comments(
            &ring,
            "p1",
            "ana/b1",
            vec![
                (7, None, "u1".into(), sealed, String::new()),
                (8, Some(7), "u2".into(), sealed_reply, String::new()),
                (9, Some(7), "u2".into(), sealed_elsewhere, String::new()),
            ],
        );
        assert_eq!(opened.iter().map(|comment| comment.id).collect::<Vec<_>>(), vec![7, 8]);
        let bad = CommentPlain { path: "../etc/passwd".into(), ..plain };
        assert!(seal_comment(&key, "p1", "ana/b1", None, &bad).is_err());
    }

    #[test]
    fn a_mirror_is_an_https_address_with_no_sign_in() {
        assert!(check_mirror_url("https://github.com/acme/app.git").is_ok());
        for bad in ["http://github.com/acme/app.git", "https://t:x@github.com/acme/app.git", "git@github.com:acme/app.git", "file:///tmp/x", "https://github.com", "https://github.com/a?x=1"] {
            assert!(check_mirror_url(bad).is_err(), "{bad}");
        }
    }

    fn commit_all(repo: &Repository, message: &str) -> git2::Oid {
        let mut index = repo.index().unwrap();
        index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let signature = git2::Signature::now("t", "t@example.com").unwrap();
        let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        repo.commit(Some("HEAD"), &signature, &signature, message, &tree, &parents).unwrap()
    }

    #[test]
    fn a_hunk_reverts_to_main_or_is_staged_in_the_branchs_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let file = dir.path().join("a.txt");
        let base: String = (1..=30).map(|n| format!("line {n}\n")).collect();
        std::fs::write(&file, &base).unwrap();
        let main = commit_all(&repo, "base");
        repo.reference(&format!("{REMOTE_PREFIX}main"), main, true, "t").unwrap();
        let changed = base.replace("line 2\n", "line two\n").replace("line 28\n", "line twenty-eight\n");
        std::fs::write(&file, &changed).unwrap();

        act_on_hunk(dir.path(), MAIN, "a.txt", 0, HunkAction::Accept).unwrap();
        let staged = repo.diff_tree_to_index(Some(&repo.find_commit(main).unwrap().tree().unwrap()), None, None).unwrap();
        let staged = patch_text(&staged).unwrap();
        assert!(staged.contains("+line two"));
        assert!(!staged.contains("twenty-eight"));

        act_on_hunk(dir.path(), MAIN, "a.txt", 1, HunkAction::Revert).unwrap();
        let now = std::fs::read_to_string(&file).unwrap();
        assert!(now.contains("line two\n"));
        assert!(now.contains("line 28\n"));
        assert!(!now.contains("twenty-eight"));

        std::fs::write(&file, base.replace("line 2\n", "line deux\n")).unwrap();
        assert!(act_on_hunk(dir.path(), MAIN, "a.txt", 3, HunkAction::Revert).is_err());
        assert!(act_on_hunk(dir.path(), MAIN, "../a.txt", 0, HunkAction::Revert).is_err());
    }
}
