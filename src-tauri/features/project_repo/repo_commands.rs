use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use git2::Repository;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::group_sync::KeyServer;
use super::record::Update;
use super::service::{project_key_ring, sync_project_keys, ServerKeys};
use super::sync::{Cursor, ProjectSync, SignerDirectory, SyncError, UpdateSigner, REMOTE_PREFIX};
use super::transport::ServerTransport;
use super::trust::{judge, verify};
use super::vault::Vault;

pub(super) struct Ctx {
    pub(super) server: crate::server_api::Server,
    pub(super) account: String,
    pub(super) device: String,
    pub(super) store: database::store::Store,
}

pub(super) fn ctx() -> Result<Ctx, String> {
    let server = crate::server_api::active()?;
    let account = server.account().to_owned();
    let (device, _) = crate::server_api::device().ok_or("This computer has no device id yet.")?;
    let store = crate::server_api::store().ok_or("Misty's data isn't open yet.")?;
    Ok(Ctx { server, account, device, store })
}

#[derive(Deserialize)]
struct WireMe {
    #[serde(default)]
    id: String,
    #[serde(default)]
    username: String,
}

pub(super) fn checked_username(account: &str, id: &str, username: &str) -> Result<String, String> {
    if id != account {
        return Err("The server answered for another account. Sign in again.".into());
    }
    if !super::record::valid_username(username) {
        return Err("Your Misty username can't start a branch name.".into());
    }
    Ok(username.to_owned())
}

impl Ctx {
    pub(super) fn username(&self) -> Result<String, String> {
        let me: WireMe = tauri::async_runtime::block_on(self.server.json(reqwest::Method::GET, "/me", None)).map_err(String::from)?;
        checked_username(&self.account, &me.id, &me.username)
    }
}

pub(super) fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only Misty's own windows can do that.".into())
    }
}

#[derive(Default, Serialize, Deserialize)]
struct SavedCursor {
    update: u64,
    pack: u64,
    branches: BTreeMap<String, (u64, String)>,
}

impl SavedCursor {
    fn into_cursor(self) -> Cursor {
        Cursor {
            update: self.update,
            pack: self.pack,
            branches: self
                .branches
                .into_iter()
                .filter_map(|(branch, (seq, hash))| Some((branch, (seq, hex::decode(hash).ok()?))))
                .collect(),
        }
    }

    fn from_cursor(cursor: &Cursor) -> Self {
        Self {
            update: cursor.update,
            pack: cursor.pack,
            branches: cursor
                .branches
                .iter()
                .map(|(branch, (seq, hash))| (branch.clone(), (*seq, hex::encode(hash))))
                .collect(),
        }
    }
}

pub(super) fn clone_of(ctx: &Ctx, project_id: &str) -> Result<Option<(PathBuf, Cursor)>, String> {
    let connection = ctx.store.connect().map_err(|error| error.to_string())?;
    let row: Option<(String, String)> = connection
        .query_row(
            "SELECT path, cursor FROM project_repo_clones WHERE account = ?1 AND project_id = ?2",
            params![ctx.account, project_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(row.map(|(path, cursor)| {
        let saved: SavedCursor = serde_json::from_str(&cursor).unwrap_or_default();
        (PathBuf::from(path), saved.into_cursor())
    }))
}

fn save_clone(ctx: &Ctx, project_id: &str, path: &Path, cursor: &Cursor) -> Result<(), String> {
    let connection = ctx.store.connect().map_err(|error| error.to_string())?;
    let cursor = serde_json::to_string(&SavedCursor::from_cursor(cursor)).map_err(|error| error.to_string())?;
    connection
        .execute(
            "INSERT INTO project_repo_clones (account, project_id, path, cursor) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(account, project_id) DO UPDATE SET path = excluded.path, cursor = excluded.cursor",
            params![ctx.account, project_id, path.to_string_lossy(), cursor],
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
}

struct TrustedSigners(BTreeMap<String, [u8; 32]>);

impl SignerDirectory for TrustedSigners {
    fn verifies(&self, update: &Update) -> bool {
        self.0
            .get(&format!("{}/{}", update.user_id, update.device_id))
            .is_some_and(|key| verify(key, &update.signed_bytes(), &update.signature))
    }
}

fn trusted_signers(ctx: &Ctx, project_id: &str) -> Result<TrustedSigners, String> {
    let keys = ServerKeys::new(ctx.server.clone());
    let state = keys.state(project_id)?;
    let vault = Vault::open(ctx.store.clone(), &ctx.account, &ctx.device)?;
    let mut pins = vault.pins()?;
    let verdict = judge(&state.roster, &state.recovery, &mut pins);
    vault.save_pins(&pins)?;
    Ok(TrustedSigners(
        verdict
            .trusted
            .into_iter()
            .map(|(user, device, key)| (format!("{user}/{device}"), key))
            .collect(),
    ))
}

struct Signer<'a> {
    user: &'a str,
    device: &'a str,
    identity: crate::devices::identity::DeviceIdentity,
}

impl UpdateSigner for Signer<'_> {
    fn user_id(&self) -> &str {
        self.user
    }
    fn device_id(&self) -> &str {
        self.device
    }
    fn sign(&self, update: &Update) -> Result<Vec<u8>, SyncError> {
        self.identity
            .sign_project_record(&update.signed_bytes())
            .map_err(|error| SyncError::Server(error.to_string()))
    }
}

fn scratch(ctx: &Ctx, project_id: &str) -> Result<PathBuf, String> {
    let dir = crate::server_api::data_dir()
        .ok_or("Misty's data folder isn't known yet.")?
        .join("project-packs")
        .join(format!("{}-{}", ctx.account, project_id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '_', "-")));
    file_access::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    Ok(dir)
}

pub(super) fn fetch(ctx: &Ctx, project_id: &str, path: &Path, mut cursor: Cursor) -> Result<Cursor, String> {
    sync_project_keys(project_id)?;
    let repo = Repository::open(path).map_err(|error| error.message().to_owned())?;
    let keys = project_key_ring(project_id)?;
    let directory = trusted_signers(ctx, project_id)?;
    let transport = ServerTransport::new(ctx.server.clone());
    let scratch = scratch(ctx, project_id)?;
    let sync = ProjectSync { project_id, repo: &repo, transport: &transport, keys: &keys, directory: &directory, scratch: &scratch };
    sync.fetch(&mut cursor).map_err(|error| error.to_string())?;
    save_clone(ctx, project_id, path, &cursor)?;
    Ok(cursor)
}

#[derive(Serialize)]
pub struct BranchView {
    name: String,
    commit: String,
    summary: String,
    author: String,
    time: i64,
    ahead: usize,
    behind: usize,
    mine: bool,
}

#[derive(Serialize)]
pub struct RepoView {
    path: String,
    branches: Vec<BranchView>,
}

fn branches(repo: &Repository, username_prefix: Option<&str>) -> Result<Vec<BranchView>, String> {
    let main = repo
        .find_reference(&format!("{REMOTE_PREFIX}main"))
        .ok()
        .and_then(|reference| reference.target());
    let mut out = Vec::new();
    for reference in repo.references_glob(&format!("{REMOTE_PREFIX}*")).map_err(|error| error.message().to_owned())? {
        let reference = reference.map_err(|error| error.message().to_owned())?;
        let Some(name) = reference.name().and_then(|name| name.strip_prefix(REMOTE_PREFIX)) else { continue };
        let Ok(commit) = reference.peel_to_commit() else { continue };
        let (ahead, behind) = match main {
            Some(main) if main != commit.id() => repo.graph_ahead_behind(commit.id(), main).unwrap_or((0, 0)),
            _ => (0, 0),
        };
        out.push(BranchView {
            name: name.to_owned(),
            commit: commit.id().to_string(),
            summary: commit.summary().unwrap_or("").to_owned(),
            author: commit.author().name().unwrap_or("").to_owned(),
            time: commit.time().seconds(),
            ahead,
            behind,
            mine: username_prefix.is_some_and(|prefix| name.starts_with(&format!("{prefix}/"))),
        });
    }
    out.sort_by(|a, b| b.time.cmp(&a.time));
    Ok(out)
}

#[tauri::command]
pub async fn project_repo_open(webview: tauri::Webview, project_id: String, parent: Option<String>, name: Option<String>) -> Result<Option<RepoView>, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let (path, cursor) = match (clone_of(&ctx, &project_id)?, parent) {
            (Some(found), _) => found,
            (None, Some(parent)) => {
                let folder = name
                    .unwrap_or_else(|| project_id.clone())
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                    .collect::<String>();
                let path = PathBuf::from(parent).join(folder);
                if file_access::fs::exists(&path) {
                    return Err("A folder with that name is already there.".into());
                }
                Repository::init(&path).map_err(|error| error.message().to_owned())?;
                let cursor = Cursor::default();
                save_clone(&ctx, &project_id, &path, &cursor)?;
                (path, cursor)
            }
            (None, None) => return Ok(None),
        };
        fetch(&ctx, &project_id, &path, cursor)?;
        let repo = Repository::open(&path).map_err(|error| error.message().to_owned())?;
        let username = ctx.username().ok();
        Ok(Some(RepoView { path: path.to_string_lossy().into_owned(), branches: branches(&repo, username.as_deref())? }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_repo_push(webview: tauri::Webview, project_id: String, branch: String) -> Result<(), String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let (path, cursor) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let cursor = fetch(&ctx, &project_id, &path, cursor)?;
        let repo = Repository::open(&path).map_err(|error| error.message().to_owned())?;
        let keys = project_key_ring(&project_id)?;
        let key = keys.newest().ok_or("This computer has no key for the Project yet.")?;
        let directory = trusted_signers(&ctx, &project_id)?;
        let transport = ServerTransport::new(ctx.server.clone());
        let scratch = scratch(&ctx, &project_id)?;
        let identity = crate::devices::identity::DeviceIdentity::load(&ctx.account, &ctx.device).map_err(|error| error.to_string())?;
        let signer = Signer { user: &ctx.account, device: &ctx.device, identity };
        if branch == super::branches::MAIN || !super::record::valid_branch_name(&branch) {
            return Err("Nobody pushes to main. Push a branch of yours.".into());
        }
        let username = ctx.username()?;
        if super::record::branch_owner(&branch) != Some(username.as_str()) {
            return Err(format!("You push only your own branches, under {username}/."));
        }
        let local = repo
            .find_reference(&format!("refs/heads/{branch}"))
            .and_then(|reference| reference.peel_to_commit())
            .map_err(|error| error.message().to_owned())?
            .id();
        let remote_tip = |name: &str| repo.find_reference(&format!("{REMOTE_PREFIX}{name}")).ok().and_then(|reference| reference.target());
        let from = remote_tip(&branch).or_else(|| remote_tip(super::branches::MAIN).and_then(|main| repo.merge_base(main, local).ok()));
        super::branches::check_outgoing(&repo, from, local)?;
        let sync = ProjectSync { project_id: &project_id, repo: &repo, transport: &transport, keys: &keys, directory: &directory, scratch: &scratch };
        sync.push(&cursor, &branch, &key, &signer).map_err(|error| error.to_string())?;
        fetch(&ctx, &project_id, &path, cursor).map(|_| ())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_repo_diff(webview: tauri::Webview, project_id: String, branch: String, base: Option<String>) -> Result<super::review::BranchDiff, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let (path, _) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let username = ctx.username().ok();
        super::review::branch_diff(&ctx, &project_id, &path, &branch, base.as_deref(), username.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

fn worktrees_root(project_id: &str) -> Result<PathBuf, String> {
    super::project_clones_root().map(|root| root.join(project_id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '_', "-")))
}

#[tauri::command]
pub async fn project_branch_suggest(
    webview: tauri::Webview,
    project_id: String,
    words: String,
    proposed: Option<String>,
) -> Result<String, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let (path, _) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let username = ctx.username()?;
        let repo = Repository::open(&path).map_err(|error| error.message().to_owned())?;
        let existing = super::branches::existing_branches(&repo);
        Ok(proposed
            .and_then(|slug| super::branches::branch_from_slug(&username, &slug, &existing))
            .unwrap_or_else(|| super::branches::suggest_branch(&username, &words, &existing)))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_chat_start(
    webview: tauri::Webview,
    project_id: String,
    conversation: String,
    branch: String,
    mode: String,
    existing: bool,
) -> Result<super::branches::ChatBranch, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let (path, cursor) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let username = ctx.username()?;
        fetch(&ctx, &project_id, &path, cursor)?;
        let folder = super::branches::start_branch(&path, &worktrees_root(&project_id)?, &conversation, &branch, &mode, &username, existing)?;
        let found = super::branches::ChatBranch {
            project_id: project_id.clone(),
            branch: branch.trim().to_owned(),
            mode: mode.clone(),
            folder: folder.to_string_lossy().into_owned(),
        };
        let connection = ctx.store.connect().map_err(|error| error.to_string())?;
        connection
            .execute(
                "INSERT INTO project_chat_branches (account, conversation, project_id, branch, mode, folder) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(account, conversation) DO UPDATE SET project_id = excluded.project_id, branch = excluded.branch, mode = excluded.mode, folder = excluded.folder",
                params![ctx.account, conversation, found.project_id, found.branch, found.mode, found.folder],
            )
            .map_err(|error| error.to_string())?;
        Ok(found)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_chat_branch(webview: tauri::Webview, conversation: String) -> Result<Option<super::branches::ChatBranch>, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        Ok(super::branches::chat_branch(&ctx.store, &ctx.account, &conversation))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_gitignore_check(webview: tauri::Webview, project_id: String) -> Result<Vec<String>, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let (path, _) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let current = file_access::fs::read_to_string(path.join(".gitignore")).unwrap_or_default();
        Ok(super::branches::gitignore_fixes(&current).into_iter().map(str::to_owned).collect())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_gitignore_fix(webview: tauri::Webview, project_id: String) -> Result<String, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let (path, cursor) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let username = ctx.username()?;
        fetch(&ctx, &project_id, &path, cursor)?;
        let repo = Repository::open(&path).map_err(|error| error.message().to_owned())?;
        super::branches::propose_gitignore(&repo, &username)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Deserialize)]
struct WireApproval {
    record: String,
    signature: String,
}

#[derive(Deserialize)]
struct WireApprovals {
    #[serde(default)]
    approvals: Vec<WireApproval>,
}

fn approvals_path(project_id: &str) -> String {
    format!("/projects/{}/repo/approvals", crate::server_api::segment(project_id))
}

fn current_approvals(ctx: &Ctx, project_id: &str, branch: &str, head: &[u8]) -> Result<Vec<super::record::Approval>, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let path = format!("{}?branch={}", approvals_path(project_id), crate::server_api::segment(branch));
    let listed: WireApprovals = tauri::async_runtime::block_on(ctx.server.json(reqwest::Method::GET, &path, None)).map_err(String::from)?;
    let directory = trusted_signers(ctx, project_id)?;
    Ok(listed
        .approvals
        .into_iter()
        .filter_map(|wire| {
            let record = STANDARD.decode(wire.record).ok()?;
            let signature = STANDARD.decode(wire.signature).ok()?;
            let approval = super::record::Approval::decode(&record, signature)?;
            let key = directory.0.get(&format!("{}/{}", approval.user_id, approval.device_id))?;
            (approval.project_id == project_id
                && approval.target_branch == super::branches::MAIN
                && approval.source_branch == branch
                && approval.source_hash == head
                && verify(key, &approval.signed_bytes(), &approval.signature))
            .then_some(approval)
        })
        .collect())
}

#[derive(Serialize)]
pub struct ApprovalView {
    count: usize,
    by: Vec<String>,
}

#[tauri::command]
pub async fn project_repo_approvals(webview: tauri::Webview, project_id: String, branch: String) -> Result<ApprovalView, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let (path, cursor) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let cursor = fetch(&ctx, &project_id, &path, cursor)?;
        let Some((_, head)) = cursor.branches.get(&branch) else {
            return Ok(ApprovalView { count: 0, by: Vec::new() });
        };
        let approvals = current_approvals(&ctx, &project_id, &branch, head)?;
        Ok(ApprovalView { count: approvals.len(), by: approvals.into_iter().map(|approval| approval.user_id).collect() })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_repo_approve(webview: tauri::Webview, project_id: String, branch: String) -> Result<(), String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        let ctx = ctx()?;
        let (path, cursor) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let cursor = fetch(&ctx, &project_id, &path, cursor)?;
        let (_, head) = cursor.branches.get(&branch).ok_or("That branch isn't in the Project yet.")?;
        let identity = crate::devices::identity::DeviceIdentity::load(&ctx.account, &ctx.device).map_err(|error| error.to_string())?;
        let mut approval = super::record::Approval {
            project_id: project_id.clone(),
            target_branch: super::branches::MAIN.into(),
            source_branch: branch.clone(),
            source_hash: head.clone(),
            user_id: ctx.account.clone(),
            device_id: ctx.device.clone(),
            created_ms: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
            signature: Vec::new(),
        };
        approval.signature = identity.sign_project_record(&approval.signed_bytes()).map_err(|error| error.to_string())?;
        let body = serde_json::json!({ "record": STANDARD.encode(approval.signed_bytes()), "signature": STANDARD.encode(&approval.signature) });
        tauri::async_runtime::block_on(ctx.server.send(reqwest::Method::POST, &approvals_path(&project_id), Some(body))).map_err(String::from)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_repo_merge(webview: tauri::Webview, project_id: String, branch: String) -> Result<(), String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let (path, cursor) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let username = ctx.username()?;
        let cursor = fetch(&ctx, &project_id, &path, cursor)?;
        let repo = Repository::open(&path).map_err(|error| error.message().to_owned())?;
        let (from, next) = super::branches::merge_main(&repo, &branch, &username)?;
        super::branches::check_outgoing(&repo, from, next)?;
        let (_, head) = cursor.branches.get(&branch).ok_or("That branch isn't in the Project yet.")?;
        let approvals = current_approvals(&ctx, &project_id, &branch, head)?;
        let keys = project_key_ring(&project_id)?;
        let key = keys.newest().ok_or("This computer has no key for the Project yet.")?;
        let directory = trusted_signers(&ctx, &project_id)?;
        let transport = ServerTransport::new(ctx.server.clone());
        let scratch = scratch(&ctx, &project_id)?;
        let identity = crate::devices::identity::DeviceIdentity::load(&ctx.account, &ctx.device).map_err(|error| error.to_string())?;
        let signer = Signer { user: &ctx.account, device: &ctx.device, identity };
        let sync = ProjectSync { project_id: &project_id, repo: &repo, transport: &transport, keys: &keys, directory: &directory, scratch: &scratch };
        let sent = sync.merge_into_main(&cursor, &branch, approvals, &key, &signer).map_err(|error| error.to_string());
        if sent.is_err() {
            match from {
                Some(from) => {
                    let _ = repo.reference("refs/heads/main", from, true, "Merge refused");
                }
                None => {
                    let _ = repo.find_reference("refs/heads/main").and_then(|mut reference| reference.delete());
                }
            }
        }
        sent?;
        fetch(&ctx, &project_id, &path, cursor).map(|_| ())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_repo_catch_up(webview: tauri::Webview, project_id: String, branch: String) -> Result<super::branches::CaughtUp, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let (path, cursor) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let username = ctx.username()?;
        fetch(&ctx, &project_id, &path, cursor)?;
        let repo = Repository::open(&path).map_err(|error| error.message().to_owned())?;
        let connection = ctx.store.connect().map_err(|error| error.to_string())?;
        let folder: Option<String> = connection
            .query_row(
                "SELECT folder FROM project_chat_branches WHERE account = ?1 AND project_id = ?2 AND branch = ?3 LIMIT 1",
                params![ctx.account, project_id, branch],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        super::branches::catch_up(&repo, &branch, &username, folder.as_deref().map(Path::new))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_live_changes(webview: tauri::Webview, project_id: String, branch: String) -> Result<Vec<super::live::LiveFile>, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = ctx()?;
        let (path, _) = clone_of(&ctx, &project_id)?.ok_or("This Project has no clone on this computer yet.")?;
        let repo = Repository::open(&path).map_err(|error| error.message().to_owned())?;
        let live = super::live::pull(&project_id, &branch)?;
        let mut others = BTreeMap::new();
        for other in super::branches::existing_branches(&repo) {
            if other == branch || other == super::branches::MAIN {
                continue;
            }
            if let Ok(files) = super::live::pull(&project_id, &other) {
                if !files.is_empty() {
                    others.insert(other, files);
                }
            }
        }
        Ok(super::live::changes_against_main(&repo, &live, &others))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_live_presence(webview: tauri::Webview, project_id: String) -> Result<Vec<super::live::PresenceLine>, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || super::live::presence(&project_id))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::checked_username;

    #[test]
    fn the_username_comes_only_from_the_signed_in_account() {
        assert_eq!(checked_username("u_1", "u_1", "matt").as_deref(), Ok("matt"));
        assert!(checked_username("u_1", "u_2", "matt").is_err());
        assert!(checked_username("u_1", "u_1", "").is_err());
        assert!(checked_username("u_1", "u_1", "Matt/x").is_err());
    }
}
