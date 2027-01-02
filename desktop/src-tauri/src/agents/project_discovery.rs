//! Read-only discovery of local code projects across external agent tools and editors
//! (Cursor, VS Code, Windsurf, Zed, JetBrains, Claude Code, Codex, OpenCode, Gemini CLI)
//! plus an optional user-selected root folder.
//!
//! Security boundaries (`SECURITY.md`):
//! - Strictly read-only: never modifies external databases, config files, or repositories.
//! - Never reads credentials, API keys, tokens, or `.env` files.
//! - Validates every candidate folder via `chosen_folder` + `check_root`, rejecting symlinks
//!   that escape or target protected paths (Misty data, keychains, system directories).
//! - Collapses git worktrees under their canonical main repository root.
//! - Never auto-adds or silently grants any folder into `project_folders`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use misty_core::files::fs;
use misty_core::storage::store::Store;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::agents::run_control::windows::account_of_window;
use crate::agents::shared_folders::{check_root, plain_path};
use crate::app::runtime::MistyRuntime;
use crate::project::person_window;
use crate::repository::discover::discover_repos;

const MAX_PROJECTS: usize = 300;
const MAX_WORKSPACE_STORAGE_DIRS: usize = 300;
const MAX_INSTRUCTION_FILES: usize = 16;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredAgentProject {
    pub path: String,
    pub name: String,
    pub sources: Vec<String>,
    pub is_git: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_branch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_url: Option<String>,
    pub instruction_files: Vec<String>,
    pub worktree_count: usize,
    pub folder_linked: bool,
    pub last_seen_ms: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProjectsDiscoverResponse {
    pub projects: Vec<DiscoveredAgentProject>,
    pub warnings: Vec<String>,
    pub passive_count: usize,
}

struct Accumulator {
    sources: BTreeSet<String>,
    worktrees: BTreeSet<String>,
    is_git: bool,
    current_branch: Option<String>,
    remote_url: Option<String>,
    last_seen_ms: i64,
}

fn app_support_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir().map(|h| h.join("Library").join("Application Support"))
    }
    #[cfg(target_os = "windows")]
    {
        dirs::config_dir()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        dirs::config_dir()
    }
}

fn file_mtime_ms(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn decode_file_uri(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    let without_scheme = trimmed
        .strip_prefix("file:///")
        .map(|rest| format!("/{rest}"))
        .or_else(|| {
            trimmed
                .strip_prefix("file://localhost/")
                .map(|rest| format!("/{rest}"))
        })?;
    let decoded = percent_decode(&without_scheme);
    #[cfg(target_os = "windows")]
    let normalized = decoded.strip_prefix('/').unwrap_or(&decoded).to_owned();
    #[cfg(not(target_os = "windows"))]
    let normalized = decoded;
    (!normalized.is_empty()).then(|| PathBuf::from(normalized))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Parses VS Code / Cursor / Windsurf `history.recentlyOpenedPathsList` JSON payload.
pub(crate) fn parse_vscode_recent_paths(json_text: &str) -> Vec<PathBuf> {
    let Ok(val) = serde_json::from_str::<Value>(json_text) else {
        return Vec::new();
    };
    let Some(entries) = val.get("entries").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries {
        if let Some(uri) = entry.get("folderUri").and_then(Value::as_str) {
            if let Some(path) = decode_file_uri(uri) {
                out.push(path);
            }
        } else if let Some(uri) = entry
            .get("workspace")
            .and_then(|w| w.get("configPath"))
            .and_then(Value::as_str)
        {
            if let Some(path) = decode_file_uri(uri).and_then(|p| p.parent().map(Path::to_path_buf))
            {
                out.push(path);
            }
        }
    }
    out
}

/// Parses JetBrains `recentProjects.xml` entries (`key="$USER_HOME$/..."`).
pub(crate) fn parse_jetbrains_recent_xml(xml: &str, home: &Path) -> Vec<PathBuf> {
    let home_str = home.to_string_lossy();
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(idx) = rest.find("key=\"") {
        rest = &rest[idx + 5..];
        let Some(end) = rest.find('"') else {
            break;
        };
        let raw = &rest[..end];
        rest = &rest[end + 1..];
        if raw.contains("$USER_HOME$") {
            let expanded = raw.replace("$USER_HOME$", &home_str);
            out.push(PathBuf::from(expanded));
        } else if raw.starts_with('/') {
            out.push(PathBuf::from(raw));
        }
    }
    out
}

/// Detects common repo-level agent instruction files strictly inside `repo_root`, rejecting symlinks.
pub(crate) fn detect_instruction_files(repo_root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let direct_candidates = [
        "CLAUDE.md",
        "AGENTS.md",
        ".github/copilot-instructions.md",
        ".cursorrules",
    ];
    for rel in direct_candidates {
        let full = repo_root.join(rel);
        if let Ok(meta) = fs::symlink_metadata(&full) {
            if !meta.file_type().is_symlink() && meta.is_file() {
                found.push(rel.to_owned());
            }
        }
    }
    let cursor_rules = repo_root.join(".cursor").join("rules");
    if let Ok(meta) = fs::symlink_metadata(&cursor_rules) {
        if !meta.file_type().is_symlink() && meta.is_dir() {
            if let Ok(entries) = fs::read_dir(&cursor_rules) {
                let mut rules: Vec<String> = entries
                    .flatten()
                    .filter_map(|entry| {
                        let sym = fs::symlink_metadata(&entry.path()).ok()?;
                        if sym.file_type().is_symlink() || !sym.is_file() {
                            return None;
                        }
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if name.ends_with(".md") || name.ends_with(".mdc") {
                            Some(format!(".cursor/rules/{name}"))
                        } else {
                            None
                        }
                    })
                    .collect();
                rules.sort();
                found.extend(rules);
            }
        }
    }
    found.truncate(MAX_INSTRUCTION_FILES);
    found
}

fn collect_vscode_family(user_dir: &Path) -> Vec<(PathBuf, i64)> {
    let mut out = Vec::new();
    let state_db = user_dir.join("globalStorage").join("state.vscdb");
    if let Ok(meta) = fs::symlink_metadata(&state_db) {
        if !meta.file_type().is_symlink() && meta.is_file() {
            let mtime = file_mtime_ms(&state_db);
            if let Ok(conn) = Connection::open_with_flags(
                &state_db,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            ) {
                if let Ok(raw) = conn.query_row(
                    "SELECT value FROM ItemTable WHERE key = 'history.recentlyOpenedPathsList'",
                    [],
                    |row| row.get::<_, String>(0),
                ) {
                    for path in parse_vscode_recent_paths(&raw) {
                        out.push((path, mtime));
                    }
                }
            }
        };
    }

    let ws_storage = user_dir.join("workspaceStorage");
    if let Ok(entries) = fs::read_dir(&ws_storage) {
        for entry in entries.flatten().take(MAX_WORKSPACE_STORAGE_DIRS) {
            let ws_json = entry.path().join("workspace.json");
            let Ok(meta) = fs::symlink_metadata(&ws_json) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 256 * 1024 {
                continue;
            }
            let Ok(text) = fs::read_to_string(&ws_json) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if let Some(uri) = val.get("folder").and_then(Value::as_str) {
                if let Some(path) = decode_file_uri(uri) {
                    out.push((path, file_mtime_ms(&ws_json)));
                }
            }
        }
    }
    out
}

fn collect_zed_projects(home: &Path) -> Vec<(PathBuf, i64)> {
    let mut candidates = Vec::new();
    if let Some(app_support) = app_support_dir() {
        candidates.push(
            app_support
                .join("Zed")
                .join("db")
                .join("0-stable")
                .join("db.sqlite"),
        );
        candidates.push(
            app_support
                .join("Zed")
                .join("db")
                .join("0-global")
                .join("db.sqlite"),
        );
    }
    candidates.push(
        home.join(".local")
            .join("share")
            .join("zed")
            .join("db")
            .join("0-stable")
            .join("db.sqlite"),
    );

    let mut out = Vec::new();
    for db_path in candidates {
        let Ok(meta) = fs::symlink_metadata(&db_path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let mtime = file_mtime_ms(&db_path);
        let Ok(conn) = Connection::open_with_flags(
            &db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) else {
            continue;
        };
        let Ok(mut stmt) = conn.prepare("SELECT paths FROM workspaces LIMIT 200") else {
            continue;
        };
        if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
            for raw in rows.flatten() {
                for line in raw.lines() {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        out.push((PathBuf::from(trimmed), mtime));
                    }
                }
            }
        };
    }
    out
}

fn collect_jetbrains_projects(home: &Path) -> Vec<(PathBuf, i64)> {
    let mut roots = Vec::new();
    if let Some(app_support) = app_support_dir() {
        roots.push(app_support.join("JetBrains"));
    }
    roots.push(home.join(".config").join("JetBrains"));

    let mut out = Vec::new();
    for jb_root in roots {
        let Ok(entries) = fs::read_dir(&jb_root) else {
            continue;
        };
        for entry in entries.flatten().take(32) {
            let xml_path = entry.path().join("options").join("recentProjects.xml");
            let Ok(meta) = fs::symlink_metadata(&xml_path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 2 * 1024 * 1024 {
                continue;
            }
            if let Ok(text) = fs::read_to_string(&xml_path) {
                let mtime = file_mtime_ms(&xml_path);
                for path in parse_jetbrains_recent_xml(&text, home) {
                    out.push((path, mtime));
                }
            }
        }
    }
    out
}

fn collect_opencode_projects(home: &Path) -> Vec<(PathBuf, i64)> {
    let mut out = Vec::new();
    let project_dir = home
        .join(".local")
        .join("share")
        .join("opencode")
        .join("storage")
        .join("project");
    if let Ok(entries) = fs::read_dir(&project_dir) {
        for entry in entries.flatten().take(200) {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 512 * 1024 {
                continue;
            }
            if let Ok(text) = fs::read_to_string(&path) {
                if let Ok(val) = serde_json::from_str::<Value>(&text) {
                    for key in ["worktree", "directory", "path"] {
                        if let Some(dir) = val.get(key).and_then(Value::as_str) {
                            if !dir.trim().is_empty() {
                                out.push((PathBuf::from(dir.trim()), file_mtime_ms(&path)));
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

fn collect_gemini_projects(home: &Path) -> Vec<(PathBuf, i64)> {
    let mut out = Vec::new();
    let projects_json = home.join(".gemini").join("projects.json");
    if let Ok(meta) = fs::symlink_metadata(&projects_json) {
        if !meta.file_type().is_symlink() && meta.is_file() && meta.len() <= 2 * 1024 * 1024 {
            if let Ok(text) = fs::read_to_string(&projects_json) {
                let mtime = file_mtime_ms(&projects_json);
                if let Ok(val) = serde_json::from_str::<Value>(&text) {
                    if let Some(map) = val.get("projects").and_then(Value::as_object) {
                        for key in map.keys() {
                            if key.starts_with('/') || key.contains(':') {
                                out.push((PathBuf::from(key), mtime));
                            }
                        }
                    } else if let Some(map) = val.as_object() {
                        for key in map.keys() {
                            if key.starts_with('/') || key.contains(':') {
                                out.push((PathBuf::from(key), mtime));
                            }
                        }
                    }
                }
            }
        };
    }
    out
}

fn collect_claude_and_codex_projects() -> Vec<(&'static str, PathBuf, i64)> {
    let mut out = Vec::new();
    let roots = crate::agents::recent_folders::cli_session_roots();
    if let Some(claude_root) = roots.claude_projects.as_deref() {
        let files =
            crate::agents::recent_folders::collect_jsonl_under_root(claude_root, 3, 120, true);
        for (modified, file) in files {
            if let Ok(cwd) = extract_first_cwd_from_jsonl(&file) {
                let ms = modified
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                out.push(("claude", PathBuf::from(cwd), ms));
            }
        }
    }
    if let Some(codex_root) = roots.codex_sessions.as_deref() {
        let files =
            crate::agents::recent_folders::collect_jsonl_under_root(codex_root, 4, 120, true);
        for (modified, file) in files {
            if let Ok(cwd) = extract_first_cwd_from_jsonl(&file) {
                let ms = modified
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                out.push(("codex", PathBuf::from(cwd), ms));
            }
        }
    }
    out
}

fn extract_first_cwd_from_jsonl(path: &Path) -> Result<String, String> {
    use std::io::{BufRead, BufReader};
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let reader = BufReader::new(file);
    for line in reader.lines().take(25).flatten() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(cwd) = val.get("cwd").and_then(Value::as_str).or_else(|| {
            val.get("payload")
                .and_then(|p| p.get("cwd"))
                .and_then(Value::as_str)
        }) {
            let clean = cwd.trim();
            if !clean.is_empty() {
                return Ok(clean.to_owned());
            }
        }
    }
    Err("no cwd".into())
}

fn admit_candidate(
    candidate: &Path,
    source: &str,
    seen_ms: i64,
    branch_hint: Option<String>,
    remote_hint: Option<String>,
    protected: &[PathBuf],
    home: Option<&Path>,
    acc: &mut BTreeMap<String, Accumulator>,
) {
    // Reject symlinks directly on the candidate path before canonicalization.
    let Ok(sym_meta) = fs::symlink_metadata(candidate) else {
        return;
    };
    if sym_meta.file_type().is_symlink() {
        return;
    }
    let Ok(chosen) = misty_core::files::looks::chosen_folder(candidate) else {
        return;
    };
    if !chosen.is_folder {
        return;
    }
    let real = plain_path(&chosen.real);
    if check_root(&real, protected, home).is_err() {
        return;
    }

    let is_git = misty_core::files::looks::chosen_folder(&real.join(".git")).is_ok();
    let canonical_root = if is_git {
        misty_core::files::looks::repository_folder(&real)
            .map(|main| plain_path(&main))
            .filter(|main| check_root(main, protected, home).is_ok())
            .unwrap_or_else(|| real.clone())
    } else {
        real.clone()
    };

    let root_key = canonical_root.to_string_lossy().into_owned();
    let real_str = real.to_string_lossy().into_owned();
    let entry = acc.entry(root_key.clone()).or_insert_with(|| Accumulator {
        sources: BTreeSet::new(),
        worktrees: BTreeSet::new(),
        is_git,
        current_branch: None,
        remote_url: None,
        last_seen_ms: 0,
    });
    entry.sources.insert(source.to_owned());
    entry.is_git = entry.is_git || is_git;
    if real_str != root_key {
        entry.worktrees.insert(real_str);
    }
    if entry.current_branch.is_none() {
        entry.current_branch = branch_hint;
    }
    if entry.remote_url.is_none() {
        entry.remote_url = remote_hint;
    }
    if seen_ms > entry.last_seen_ms {
        entry.last_seen_ms = seen_ms;
    }
}

pub(crate) fn discover_projects_blocking(
    store: &Store,
    account: &str,
    protected: &[PathBuf],
    root_folder: Option<String>,
) -> Result<AgentProjectsDiscoverResponse, String> {
    let home = dirs::home_dir();
    let linked_folders = crate::engines::store::folders_of(store, account).unwrap_or_default();
    let mut acc: BTreeMap<String, Accumulator> = BTreeMap::new();
    let mut warnings: Vec<String> = Vec::new();

    if let Some(root_raw) = root_folder
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let root_path = Path::new(root_raw);
        let sym = fs::symlink_metadata(root_path)
            .map_err(|_| "That folder does not exist.".to_owned())?;
        if sym.file_type().is_symlink() {
            return Err("Symlink folders cannot be scanned directly.".into());
        }
        let chosen = misty_core::files::looks::chosen_folder(root_path)
            .map_err(|_| "That folder does not exist.".to_owned())?;
        if !chosen.is_folder {
            return Err("Choose a folder, not a file.".into());
        }
        let real_root = plain_path(&chosen.real);
        check_root(&real_root, protected, home.as_deref())?;
        match discover_repos(&real_root) {
            Ok(repos) => {
                for repo in repos {
                    admit_candidate(
                        Path::new(&repo.absolute_path),
                        "folder",
                        file_mtime_ms(Path::new(&repo.absolute_path)),
                        repo.current_branch,
                        repo.remote_url,
                        protected,
                        home.as_deref(),
                        &mut acc,
                    );
                }
            }
            Err(err) => warnings.push(err),
        }
    } else {
        if let Some(app_support) = app_support_dir() {
            for (source, folder_name) in [
                ("cursor", "Cursor"),
                ("vscode", "Code"),
                ("windsurf", "Windsurf"),
            ] {
                let user_dir = app_support.join(folder_name).join("User");
                if user_dir.is_dir() {
                    for (path, mtime) in collect_vscode_family(&user_dir) {
                        admit_candidate(
                            &path,
                            source,
                            mtime,
                            None,
                            None,
                            protected,
                            home.as_deref(),
                            &mut acc,
                        );
                    }
                }
            }
        }
        if let Some(home_dir) = home.as_deref() {
            for (path, mtime) in collect_zed_projects(home_dir) {
                admit_candidate(
                    &path,
                    "zed",
                    mtime,
                    None,
                    None,
                    protected,
                    home.as_deref(),
                    &mut acc,
                );
            }
            for (path, mtime) in collect_jetbrains_projects(home_dir) {
                admit_candidate(
                    &path,
                    "jetbrains",
                    mtime,
                    None,
                    None,
                    protected,
                    home.as_deref(),
                    &mut acc,
                );
            }
            for (path, mtime) in collect_opencode_projects(home_dir) {
                admit_candidate(
                    &path,
                    "opencode",
                    mtime,
                    None,
                    None,
                    protected,
                    home.as_deref(),
                    &mut acc,
                );
            }
            for (path, mtime) in collect_gemini_projects(home_dir) {
                admit_candidate(
                    &path,
                    "gemini",
                    mtime,
                    None,
                    None,
                    protected,
                    home.as_deref(),
                    &mut acc,
                );
            }
        }
        for (source, path, mtime) in collect_claude_and_codex_projects() {
            admit_candidate(
                &path,
                source,
                mtime,
                None,
                None,
                protected,
                home.as_deref(),
                &mut acc,
            );
        }
    }

    let mut projects: Vec<DiscoveredAgentProject> = acc
        .into_iter()
        .map(|(path_str, item)| {
            let p = Path::new(&path_str);
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| path_str.clone());
            let folder_linked = linked_folders
                .iter()
                .any(|root| crate::engines::store::within(p, root));
            let instruction_files = detect_instruction_files(p);
            DiscoveredAgentProject {
                path: path_str,
                name,
                sources: item.sources.into_iter().collect(),
                is_git: item.is_git,
                current_branch: item.current_branch,
                remote_url: item.remote_url,
                instruction_files,
                worktree_count: item.worktrees.len(),
                folder_linked,
                last_seen_ms: item.last_seen_ms,
            }
        })
        .collect();

    projects.sort_by(|a, b| {
        b.last_seen_ms
            .cmp(&a.last_seen_ms)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    projects.truncate(MAX_PROJECTS);

    let passive_count = projects.iter().filter(|p| !p.folder_linked).count();
    Ok(AgentProjectsDiscoverResponse {
        projects,
        warnings,
        passive_count,
    })
}

/// Read-only discovery of local projects from Cursor, VS Code, Windsurf, Zed, JetBrains,
/// Claude Code, Codex, OpenCode, and Gemini CLI (or an optional user-picked root folder).
#[tauri::command]
pub async fn agent_projects_discover(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: Option<String>,
    root_folder: Option<String>,
) -> Result<AgentProjectsDiscoverResponse, String> {
    person_window(&webview)?;
    let window_account = account_of_window(webview.label())
        .filter(|a| !a.trim().is_empty())
        .ok_or_else(|| "Sign in to discover local projects.".to_owned())?;
    if let Some(asked) = account
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        if asked != window_account {
            return Err("Requested account does not match the active window.".into());
        }
    }
    let store = state.environment.store();
    let protected = vec![state.environment.misty_dir()];
    crate::files::blocking(move || {
        discover_projects_blocking(&store, &window_account, &protected, root_folder)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn parses_vscode_recent_paths_and_file_uris() {
        let json = r#"{
            "entries": [
                { "folderUri": "file:///Users/alice/dev/my%20app" },
                { "workspace": { "configPath": "file:///Users/alice/dev/mono/mono.code-workspace" } }
            ]
        }"#;
        let paths = parse_vscode_recent_paths(json);
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/Users/alice/dev/my app"),
                PathBuf::from("/Users/alice/dev/mono")
            ]
        );
    }

    #[test]
    fn parses_jetbrains_recent_projects_xml() {
        let xml = r#"<application><component name="RecentProjectsManager">
            <option name="additionalInfo"><map>
                <entry key="$USER_HOME$/code/backend" />
                <entry key="/opt/shared/frontend" />
            </map></option>
        </component></application>"#;
        let paths = parse_jetbrains_recent_xml(xml, Path::new("/Users/alice"));
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/Users/alice/code/backend"),
                PathBuf::from("/opt/shared/frontend")
            ]
        );
    }

    #[test]
    fn detects_repo_instruction_files_and_skips_symlinks() {
        let base = std::env::temp_dir().join(format!(
            "misty-proj-instr-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(base.join(".cursor/rules")).unwrap();
        std::fs::create_dir_all(base.join(".github")).unwrap();
        std::fs::write(base.join("CLAUDE.md"), "# Claude").unwrap();
        std::fs::write(base.join("AGENTS.md"), "# Agents").unwrap();
        std::fs::write(base.join(".cursor/rules/style.mdc"), "# Style").unwrap();
        std::fs::write(base.join(".github/copilot-instructions.md"), "# Copilot").unwrap();

        let detected = detect_instruction_files(&base);
        assert!(detected.contains(&"CLAUDE.md".to_owned()));
        assert!(detected.contains(&"AGENTS.md".to_owned()));
        assert!(detected.contains(&".cursor/rules/style.mdc".to_owned()));
        assert!(detected.contains(&".github/copilot-instructions.md".to_owned()));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn collapses_git_worktrees_under_main_repo_and_rejects_protected_and_symlinks() {
        let base =
            std::env::temp_dir().join(format!("misty-proj-wt-{}", uuid::Uuid::new_v4().simple()));
        let main_repo = base.join("repo");
        let protected_dir = base.join("misty-protected");
        std::fs::create_dir_all(&main_repo).unwrap();
        std::fs::create_dir_all(&protected_dir).unwrap();

        assert!(Command::new("git")
            .args(["init", "-b", "main"])
            .current_dir(&main_repo)
            .status()
            .unwrap()
            .success());
        std::fs::write(main_repo.join("README.md"), "hello").unwrap();
        assert!(Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "add",
                "."
            ])
            .current_dir(&main_repo)
            .status()
            .unwrap()
            .success());
        assert!(Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "-m",
                "init"
            ])
            .current_dir(&main_repo)
            .status()
            .unwrap()
            .success());

        let wt_path = base.join("repo-wt");
        assert!(Command::new("git")
            .args(["worktree", "add", "-b", "feat", wt_path.to_str().unwrap()])
            .current_dir(&main_repo)
            .status()
            .unwrap()
            .success());

        #[cfg(unix)]
        let link_path = base.join("symlink-repo");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&main_repo, &link_path).unwrap();

        let protected = vec![std::fs::canonicalize(&protected_dir).unwrap()];
        let mut acc = BTreeMap::new();
        admit_candidate(
            &main_repo, "cursor", 100, None, None, &protected, None, &mut acc,
        );
        admit_candidate(
            &wt_path, "claude", 200, None, None, &protected, None, &mut acc,
        );
        admit_candidate(
            &protected_dir,
            "vscode",
            300,
            None,
            None,
            &protected,
            None,
            &mut acc,
        );
        #[cfg(unix)]
        admit_candidate(
            &link_path, "zed", 400, None, None, &protected, None, &mut acc,
        );

        assert_eq!(acc.len(), 1);
        let item = acc.values().next().unwrap();
        assert!(item.sources.contains("cursor"));
        assert!(item.sources.contains("claude"));
        assert!(!item.sources.contains("vscode"));
        assert!(!item.sources.contains("zed"));
        assert_eq!(item.worktrees.len(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }
}
