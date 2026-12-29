use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use misty_core::storage::store::Store;

const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_TREE_SCAN_FILES: usize = 35;

const MANIFEST_CANDIDATES: &[&str] = &[
    "misty-extensions.json",
    ".claude-plugin/marketplace.json",
    ".claude-plugin/plugin.json",
    ".mcp.json",
    "mcp.json",
    "server.json",
];

const BINARY_EXTENSIONS: &[&str] = &[
    ".exe",
    ".dll",
    ".so",
    ".dylib",
    ".bin",
    ".wasm",
    ".msi",
    ".dmg",
    ".pkg",
    ".appimage",
    ".elf",
    ".class",
    ".jar",
    ".pyc",
    ".pyo",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedRepoFile {
    pub path: String,
    pub content: Option<String>,
    pub is_binary: bool,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchedGitHubRepo {
    pub repo_url: String,
    pub owner: String,
    pub repo: String,
    pub default_branch: String,
    pub commit_sha: String,
    pub description: Option<String>,
    pub files: Vec<FetchedRepoFile>,
    pub truncated: bool,
    pub digest_sha256: String,
}

#[derive(Deserialize)]
struct RepoMeta {
    default_branch: String,
    description: Option<String>,
}

#[derive(Deserialize)]
struct CommitMeta {
    sha: String,
}

#[derive(Deserialize)]
struct TreeResponse {
    tree: Vec<TreeEntry>,
    #[serde(default)]
    truncated: bool,
}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
    #[serde(rename = "type")]
    entry_type: String,
    size: Option<usize>,
}

fn valid_segment(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('-')
        && !value.starts_with('.')
        && value != ".."
        && value.len() <= 100
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

pub fn parse_github_repo_url(raw: &str) -> Result<(String, String, String), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a GitHub repository URL (for example, github.com/owner/repo).".into());
    }
    let normalized = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else if trimmed.starts_with("github.com/") {
        format!("https://{trimmed}")
    } else if !trimmed.contains("://") && trimmed.split('/').count() == 2 {
        format!("https://github.com/{trimmed}")
    } else {
        return Err("Only public GitHub repository URLs are supported.".into());
    };

    let parsed = url::Url::parse(&normalized)
        .map_err(|_| "That GitHub repository URL could not be parsed.".to_owned())?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.host_str().map(str::to_ascii_lowercase).as_deref() != Some("github.com")
    {
        return Err("Only https://github.com/owner/repo URLs are supported.".into());
    }

    let parts: Vec<&str> = parsed
        .path_segments()
        .map(|segs| segs.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if parts.len() < 2 {
        return Err("Include both the owner and repository name (github.com/owner/repo).".into());
    }
    let owner = parts[0];
    let repo = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    if !valid_segment(owner) || !valid_segment(repo) {
        return Err("That GitHub owner or repository name contains unsupported characters.".into());
    }
    Ok((
        owner.to_owned(),
        repo.to_owned(),
        format!("https://github.com/{owner}/{repo}"),
    ))
}

fn is_unsafe_path(path: &str) -> bool {
    path.is_empty()
        || path.starts_with('/')
        || path.starts_with('-')
        || path.contains('\\')
        || path.split('/').any(|seg| seg == "..")
}

fn is_binary_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    BINARY_EXTENSIONS.iter().any(|ext| lower.ends_with(ext))
}

fn is_interesting_text(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if MANIFEST_CANDIDATES
        .iter()
        .any(|candidate| lower == candidate.to_ascii_lowercase())
    {
        return true;
    }
    if lower.ends_with("skill.md") {
        return true;
    }
    lower.ends_with(".sh")
        || lower.ends_with(".bash")
        || lower.ends_with(".zsh")
        || lower.ends_with(".ps1")
        || lower.ends_with(".bat")
        || lower.ends_with(".cmd")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

async fn fetch_raw_file(
    http: &reqwest::Client,
    owner: &str,
    repo: &str,
    commit_sha: &str,
    path: &str,
) -> Result<Option<FetchedRepoFile>, String> {
    if is_unsafe_path(path) {
        return Ok(Some(FetchedRepoFile {
            path: path.to_owned(),
            content: None,
            is_binary: false,
            sha256: None,
        }));
    }
    let url = format!("https://raw.githubusercontent.com/{owner}/{repo}/{commit_sha}/{path}");
    let resp = http
        .get(url)
        .send()
        .await
        .map_err(|_| "Could not reach raw.githubusercontent.com.".to_owned())?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub returned HTTP {} for {path}.",
            resp.status().as_u16()
        ));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|_| format!("Could not read {path} from GitHub."))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(format!("{path} exceeds the 256 KB extension file limit."));
    }
    let hash = sha256_hex(&bytes);
    match std::str::from_utf8(&bytes) {
        Ok(text) => Ok(Some(FetchedRepoFile {
            path: path.to_owned(),
            content: Some(text.to_owned()),
            is_binary: false,
            sha256: Some(hash),
        })),
        Err(_) => Ok(Some(FetchedRepoFile {
            path: path.to_owned(),
            content: None,
            is_binary: true,
            sha256: Some(hash),
        })),
    }
}

/// Fetches a public GitHub repository's extension manifests, SKILL.md files, and
/// risky file indicators read-only over HTTPS, pinned to the exact commit SHA.
/// Never runs git hooks, clones code to disk, or executes scripts.
#[tauri::command]
pub async fn extensions_fetch_github<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    repo_url: String,
) -> Result<FetchedGitHubRepo, String> {
    super::commands::person_window(&webview)?;
    let (owner, repo, canonical_url) = parse_github_repo_url(&repo_url)?;
    let http = crate::config::support::http_client()
        .map_err(|_| "Could not initialize HTTP client.".to_owned())?;

    let meta: RepoMeta = http
        .get(format!("https://api.github.com/repos/{owner}/{repo}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Could not reach GitHub API.".to_owned())?
        .error_for_status()
        .map_err(|e| {
            format!(
                "Could not load repository {owner}/{repo} from GitHub ({}).",
                e.status().map(|s| s.as_u16()).unwrap_or(0)
            )
        })?
        .json()
        .await
        .map_err(|_| "GitHub returned an unexpected repository response.".to_owned())?;

    let commit: CommitMeta = http
        .get(format!(
            "https://api.github.com/repos/{owner}/{repo}/commits/{}",
            meta.default_branch
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Could not resolve repository commit SHA.".to_owned())?
        .error_for_status()
        .map_err(|_| "Could not resolve repository default branch.".to_owned())?
        .json()
        .await
        .map_err(|_| "GitHub returned an unexpected commit response.".to_owned())?;

    let tree: TreeResponse = http
        .get(format!(
            "https://api.github.com/repos/{owner}/{repo}/git/trees/{}?recursive=1",
            commit.sha
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Could not list repository files.".to_owned())?
        .error_for_status()
        .map_err(|_| "Could not read repository tree from GitHub.".to_owned())?
        .json()
        .await
        .map_err(|_| "GitHub returned an unexpected file tree response.".to_owned())?;

    let mut files = Vec::new();
    let mut fetched_count = 0usize;
    let mut truncated = tree.truncated;
    let mut digest_hasher = Sha256::new();
    digest_hasher.update(commit.sha.as_bytes());

    for entry in &tree.tree {
        if entry.entry_type != "blob" {
            continue;
        }
        if is_unsafe_path(&entry.path) {
            files.push(FetchedRepoFile {
                path: entry.path.clone(),
                content: None,
                is_binary: false,
                sha256: None,
            });
            continue;
        }
        if is_binary_path(&entry.path) {
            files.push(FetchedRepoFile {
                path: entry.path.clone(),
                content: None,
                is_binary: true,
                sha256: None,
            });
            continue;
        }
        if !is_interesting_text(&entry.path) {
            continue;
        }
        if entry.size.unwrap_or(0) > MAX_FILE_BYTES {
            truncated = true;
            continue;
        }
        if fetched_count >= MAX_TREE_SCAN_FILES {
            truncated = true;
            break;
        }
        fetched_count += 1;
        if let Some(file) = fetch_raw_file(&http, &owner, &repo, &commit.sha, &entry.path).await? {
            if let Some(hash) = &file.sha256 {
                digest_hasher.update(file.path.as_bytes());
                digest_hasher.update(hash.as_bytes());
            }
            files.push(file);
        }
    }

    Ok(FetchedGitHubRepo {
        repo_url: canonical_url,
        owner,
        repo,
        default_branch: meta.default_branch,
        commit_sha: commit.sha,
        description: meta.description,
        files,
        truncated,
        digest_sha256: format!("{:x}", digest_hasher.finalize()),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionBindingRecord {
    pub engines: Vec<String>,
    pub bots: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionHubState {
    pub repos: Vec<serde_json::Value>,
    pub installed_ids: Vec<String>,
    pub bindings: BTreeMap<String, ExtensionBindingRecord>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn db_err(error: rusqlite::Error) -> String {
    error.to_string()
}

fn ensure_tables(conn: &rusqlite::Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS extension_repos (
            account TEXT NOT NULL,
            repo_url TEXT NOT NULL,
            commit_sha TEXT NOT NULL,
            digest_sha256 TEXT NOT NULL,
            payload_json TEXT NOT NULL,
            fetched_at INTEGER NOT NULL,
            PRIMARY KEY (account, repo_url)
        );
        CREATE TABLE IF NOT EXISTS extension_installs (
            account TEXT NOT NULL,
            extension_id TEXT NOT NULL,
            installed INTEGER NOT NULL,
            engines_json TEXT NOT NULL,
            bots_json TEXT NOT NULL,
            updated_at INTEGER NOT NULL,
            PRIMARY KEY (account, extension_id)
        );",
    )
    .map_err(db_err)
}

fn load_state(store: &Store, account: &str) -> Result<ExtensionHubState, String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;

    let mut repos_stmt = conn
        .prepare(
            "SELECT payload_json FROM extension_repos
             WHERE account = ?1
             ORDER BY fetched_at DESC",
        )
        .map_err(db_err)?;
    let repos = repos_stmt
        .query_map([account], |row| row.get::<_, String>(0))
        .map_err(db_err)?
        .filter_map(|row| row.ok().and_then(|json| serde_json::from_str(&json).ok()))
        .collect();

    let mut installs_stmt = conn
        .prepare(
            "SELECT extension_id, installed, engines_json, bots_json
             FROM extension_installs
             WHERE account = ?1",
        )
        .map_err(db_err)?;
    let mut installed_ids = Vec::new();
    let mut bindings = BTreeMap::new();
    let rows = installs_stmt
        .query_map([account], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(db_err)?;
    for row in rows {
        let (id, installed, engines_json, bots_json) = row.map_err(db_err)?;
        if installed != 0 {
            installed_ids.push(id.clone());
        }
        let engines: Vec<String> = serde_json::from_str(&engines_json).unwrap_or_default();
        let bots: Vec<String> = serde_json::from_str(&bots_json).unwrap_or_default();
        bindings.insert(id, ExtensionBindingRecord { engines, bots });
    }

    Ok(ExtensionHubState {
        repos,
        installed_ids,
        bindings,
    })
}

fn save_repo_row(
    store: &Store,
    account: &str,
    repo_url: &str,
    commit_sha: &str,
    digest_sha256: &str,
    payload: &serde_json::Value,
) -> Result<(), String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    let payload_json = serde_json::to_string(payload).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO extension_repos (account, repo_url, commit_sha, digest_sha256, payload_json, fetched_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(account, repo_url) DO UPDATE SET
           commit_sha = excluded.commit_sha,
           digest_sha256 = excluded.digest_sha256,
           payload_json = excluded.payload_json,
           fetched_at = excluded.fetched_at",
        params![account, repo_url, commit_sha, digest_sha256, payload_json, now_ms()],
    )
    .map_err(db_err)?;
    Ok(())
}

fn remove_repo_row(store: &Store, account: &str, repo_url: &str) -> Result<(), String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    conn.execute(
        "DELETE FROM extension_repos WHERE account = ?1 AND repo_url = ?2",
        params![account, repo_url],
    )
    .map_err(db_err)?;
    Ok(())
}

fn save_install_row(
    store: &Store,
    account: &str,
    extension_id: &str,
    installed: bool,
    engines: &[String],
    bots: &[String],
) -> Result<(), String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    let engines_json = serde_json::to_string(engines).map_err(|e| e.to_string())?;
    let bots_json = serde_json::to_string(bots).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO extension_installs (account, extension_id, installed, engines_json, bots_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(account, extension_id) DO UPDATE SET
           installed = excluded.installed,
           engines_json = excluded.engines_json,
           bots_json = excluded.bots_json,
           updated_at = excluded.updated_at",
        params![
            account,
            extension_id,
            if installed { 1i64 } else { 0i64 },
            engines_json,
            bots_json,
            now_ms()
        ],
    )
    .map_err(db_err)?;
    Ok(())
}

fn window_account<R: tauri::Runtime>(webview: &tauri::Webview<R>) -> Result<String, String> {
    crate::agents::run_control::windows::account_of_window(webview.label())
        .ok_or_else(|| "This window has no signed-in account.".to_owned())
}

#[tauri::command]
pub async fn extensions_state_load<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
) -> Result<ExtensionHubState, String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    load_state(&state.environment.store(), &account)
}

#[tauri::command]
pub async fn extensions_repo_save<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    repo: serde_json::Value,
) -> Result<(), String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    let repo_url = repo["repoUrl"]
        .as_str()
        .ok_or_else(|| "Missing repoUrl.".to_owned())?;
    let (_, _, canonical) = parse_github_repo_url(repo_url)?;
    let commit_sha = repo["commitSha"].as_str().unwrap_or_default();
    let digest_sha256 = repo["digestSha256"].as_str().unwrap_or_default();
    save_repo_row(
        &state.environment.store(),
        &account,
        &canonical,
        commit_sha,
        digest_sha256,
        &repo,
    )
}

#[tauri::command]
pub async fn extensions_repo_remove<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    repo_url: String,
) -> Result<(), String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    let (_, _, canonical) = parse_github_repo_url(&repo_url)?;
    remove_repo_row(&state.environment.store(), &account, &canonical)
}

#[tauri::command]
pub async fn extensions_install_save<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    extension_id: String,
    installed: bool,
    engines: Vec<String>,
    bots: Vec<String>,
) -> Result<(), String> {
    super::commands::person_window(&webview)?;
    let account = window_account(&webview)?;
    if extension_id.trim().is_empty() {
        return Err("Missing extensionId.".to_owned());
    }
    save_install_row(
        &state.environment.store(),
        &account,
        extension_id.trim(),
        installed,
        &engines,
        &bots,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_roundtrip_persists_repos_and_bindings_per_account() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("misty.db"));

        let repo = serde_json::json!({
            "repoUrl": "https://github.com/anthropics/skills",
            "owner": "anthropics",
            "repo": "skills",
            "commitSha": "abc1234",
            "digestSha256": "deadbeef",
            "extensions": []
        });
        save_repo_row(
            &store,
            "alice",
            "https://github.com/anthropics/skills",
            "abc1234",
            "deadbeef",
            &repo,
        )
        .unwrap();
        save_install_row(
            &store,
            "alice",
            "anthropics/skills:frontend",
            true,
            &["claude".into(), "codex".into()],
            &["bot:reviewer".into()],
        )
        .unwrap();

        let alice = load_state(&store, "alice").unwrap();
        assert_eq!(alice.repos.len(), 1);
        assert_eq!(alice.installed_ids, vec!["anthropics/skills:frontend"]);
        assert_eq!(
            alice.bindings["anthropics/skills:frontend"].engines,
            vec!["claude", "codex"]
        );

        let bob = load_state(&store, "bob").unwrap();
        assert!(bob.repos.is_empty());
        assert!(bob.installed_ids.is_empty());

        remove_repo_row(&store, "alice", "https://github.com/anthropics/skills").unwrap();
        assert!(load_state(&store, "alice").unwrap().repos.is_empty());
    }

    #[test]
    fn parses_valid_github_urls() {
        assert_eq!(
            parse_github_repo_url("https://github.com/anthropics/skills").unwrap(),
            (
                "anthropics".into(),
                "skills".into(),
                "https://github.com/anthropics/skills".into()
            )
        );
        assert_eq!(
            parse_github_repo_url("modelcontextprotocol/servers").unwrap(),
            (
                "modelcontextprotocol".into(),
                "servers".into(),
                "https://github.com/modelcontextprotocol/servers".into()
            )
        );
    }

    #[test]
    fn rejects_non_github_and_traversal_urls() {
        assert!(parse_github_repo_url("https://evil.example/owner/repo").is_err());
        assert!(parse_github_repo_url("https://github.com/../etc").is_err());
        assert!(parse_github_repo_url("https://user:pass@github.com/a/b").is_err());
        assert!(is_unsafe_path("../../.ssh/id_rsa"));
        assert!(is_unsafe_path("-rf"));
        assert!(is_binary_path("bin/tool.exe"));
    }
}
