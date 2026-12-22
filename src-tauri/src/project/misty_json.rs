use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MistyJsonScripts {
    pub setup: Option<String>,
    pub dev: Option<String>,
    pub settle: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MistyJsonWorktree {
    pub directory: Option<String>,
    pub branch_prefix: Option<String>,
    #[serde(default)]
    pub copy_files: Vec<String>,
    #[serde(default)]
    pub symlink_files: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MistyJsonCleanup {
    pub max_worktree_age_days: Option<u32>,
    #[serde(default)]
    pub auto_prune_merged: bool,
    #[serde(default)]
    pub remove_on_settle: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MistyJsonConfig {
    #[serde(default)]
    pub source_file: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub scripts: MistyJsonScripts,
    #[serde(default)]
    pub custom_scripts: BTreeMap<String, String>,
    #[serde(default)]
    pub worktree: MistyJsonWorktree,
    #[serde(default)]
    pub worktree_layout: Option<String>,
    #[serde(default)]
    pub cleanup: MistyJsonCleanup,
    #[serde(default)]
    pub cleanup_rules: Vec<String>,
    #[serde(default)]
    pub keep_default_branch_current: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MistyJsonHookReport {
    pub copied_files: Vec<String>,
    pub symlinked_files: Vec<String>,
    pub setup_output: Option<String>,
    pub settle_output: Option<String>,
    pub removed_worktree: bool,
    pub pruned: bool,
}

static SYNC_WATCHERS: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NativeScriptTrustRecord {
    pub file: String,
    pub sha256: String,
    pub trusted_at_ms: u64,
}

static SCRIPT_TRUST_CACHE: LazyLock<Mutex<Option<BTreeMap<String, NativeScriptTrustRecord>>>> =
    LazyLock::new(|| Mutex::new(None));

fn script_trust_store_path() -> Option<PathBuf> {
    ::files::paths::misty_home_dir().map(|home| home.join("script_trust.json"))
}

fn canonical_repo_key(repo_root: &Path) -> String {
    let canonical = std::fs::canonicalize(repo_root).unwrap_or_else(|_| repo_root.to_path_buf());
    let text = canonical.to_string_lossy().trim().to_owned();
    if text.len() > 1 {
        text.trim_end_matches(['/', '\\']).to_owned()
    } else {
        text
    }
}

fn valid_sha256_hex(raw: &str) -> bool {
    raw.len() == 64 && raw.bytes().all(|b| b.is_ascii_hexdigit())
}

fn load_trust_map_locked(
    guard: &mut Option<BTreeMap<String, NativeScriptTrustRecord>>,
) -> &mut BTreeMap<String, NativeScriptTrustRecord> {
    if guard.is_none() {
        let loaded = script_trust_store_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|raw| serde_json::from_str::<BTreeMap<String, NativeScriptTrustRecord>>(&raw).ok())
            .unwrap_or_default();
        *guard = Some(loaded);
    }
    guard.as_mut().expect("script trust cache initialized")
}

fn persist_trust_map(map: &BTreeMap<String, NativeScriptTrustRecord>) -> Result<(), String> {
    let Some(path) = script_trust_store_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Couldn't prepare script trust directory: {e}"))?;
    }
    let bytes = serde_json::to_vec_pretty(map)
        .map_err(|e| format!("Couldn't serialize script trust records: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &bytes)
        .map_err(|e| format!("Couldn't write script trust file: {e}"))?;
    std::fs::rename(&tmp, &path)
        .map_err(|e| format!("Couldn't save script trust file: {e}"))?;
    Ok(())
}

pub fn trust_repo_script(repo_root: &Path, file: &str, sha256: &str) -> Result<(), String> {
    let file = file.trim();
    let sha = sha256.trim().to_ascii_lowercase();
    if file.is_empty() || !valid_sha256_hex(&sha) {
        return Err("Invalid script trust parameters.".into());
    }
    let key = canonical_repo_key(repo_root);
    let mut guard = SCRIPT_TRUST_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let map = load_trust_map_locked(&mut guard);
    let trusted_at_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    map.insert(
        key,
        NativeScriptTrustRecord {
            file: file.to_owned(),
            sha256: sha,
            trusted_at_ms,
        },
    );
    persist_trust_map(map)
}

pub fn revoke_repo_script_trust(repo_root: &Path) -> Result<(), String> {
    let key = canonical_repo_key(repo_root);
    let mut guard = SCRIPT_TRUST_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let map = load_trust_map_locked(&mut guard);
    if map.remove(&key).is_some() {
        persist_trust_map(map)?;
    }
    Ok(())
}

pub fn is_repo_script_trusted(repo_root: &Path, file: &str, sha256: &str) -> bool {
    let file = file.trim();
    let sha = sha256.trim().to_ascii_lowercase();
    if file.is_empty() || !valid_sha256_hex(&sha) {
        return false;
    }
    let key = canonical_repo_key(repo_root);
    let mut guard = SCRIPT_TRUST_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let map = load_trust_map_locked(&mut guard);
    map.get(&key)
        .is_some_and(|rec| rec.file == file && rec.sha256 == sha)
}

pub fn verify_script_trust(repo_root: &Path, cfg: &MistyJsonConfig) -> Result<(), String> {
    let file = cfg
        .source_file
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Repository script config has no source file.".to_owned())?;
    let sha = cfg
        .sha256
        .as_deref()
        .filter(|s| valid_sha256_hex(s))
        .ok_or_else(|| "Repository script config has no valid SHA-256 digest.".to_owned())?;
    if !is_repo_script_trusted(repo_root, file, sha) {
        return Err(format!(
            "Repository script config `{file}` is not trusted for this SHA-256 digest. Review and approve it before running."
        ));
    }
    Ok(())
}

fn sha256_hex(raw: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw);
    format!("{:x}", hasher.finalize())
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OrcaYamlConfig {
    #[serde(default)]
    scripts: BTreeMap<String, String>,
    #[serde(default)]
    worktree: MistyJsonWorktree,
    #[serde(default)]
    cleanup: MistyJsonCleanup,
    #[serde(default)]
    keep_default_branch_current: bool,
}

#[derive(Debug, Default, Deserialize)]
struct T3ScriptItem {
    name: Option<String>,
    command: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct T3JsonConfig {
    #[serde(default)]
    scripts: Vec<T3ScriptItem>,
}

fn parse_orca_yaml(raw: &str) -> Result<MistyJsonConfig, String> {
    let parsed: OrcaYamlConfig =
        serde_yaml::from_str(raw).map_err(|err| format!("Invalid orca.yaml: {err}"))?;
    let mut cfg = MistyJsonConfig {
        worktree: parsed.worktree,
        cleanup: parsed.cleanup,
        keep_default_branch_current: parsed.keep_default_branch_current,
        ..Default::default()
    };
    for (key, value) in parsed.scripts {
        let trimmed = value.trim().to_owned();
        if trimmed.is_empty() {
            continue;
        }
        match key.as_str() {
            "setup" => cfg.scripts.setup = Some(trimmed),
            "dev" => cfg.scripts.dev = Some(trimmed),
            "settle" => cfg.scripts.settle = Some(trimmed),
            _ => {
                cfg.custom_scripts.insert(key, trimmed);
            }
        }
    }
    Ok(cfg)
}

fn parse_t3_json(raw: &str) -> Result<MistyJsonConfig, String> {
    let parsed: T3JsonConfig =
        serde_json::from_str(raw).map_err(|err| format!("Invalid t3.json: {err}"))?;
    let mut cfg = MistyJsonConfig::default();
    for item in parsed.scripts {
        let Some(name) = item.name.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(cmd) = item.command.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        match name {
            "setup" => cfg.scripts.setup = Some(cmd.to_owned()),
            "dev" => cfg.scripts.dev = Some(cmd.to_owned()),
            "settle" => cfg.scripts.settle = Some(cmd.to_owned()),
            _ => {
                cfg.custom_scripts.insert(name.to_owned(), cmd.to_owned());
            }
        }
    }
    Ok(cfg)
}

pub fn read_config(folder: &str) -> Result<Option<MistyJsonConfig>, String> {
    let candidates = ["misty.json", "orca.yaml", "orca.yml", "t3.json"];
    let base = Path::new(folder);
    let Some(filename) = candidates.into_iter().find(|name| base.join(name).is_file()) else {
        return Ok(None);
    };
    let file = base.join(filename);
    let raw = std::fs::read_to_string(&file)
        .map_err(|err| format!("Couldn't read {filename}: {err}"))?;
    let digest = sha256_hex(raw.as_bytes());
    let mut cfg = match filename {
        "misty.json" => serde_json::from_str::<MistyJsonConfig>(&raw)
            .map_err(|err| format!("Invalid misty.json: {err}"))?,
        "orca.yaml" | "orca.yml" => parse_orca_yaml(&raw)?,
        "t3.json" => parse_t3_json(&raw)?,
        _ => unreachable!(),
    };
    if let Some(ref dir) = cfg.worktree.directory {
        if dir.contains("..") {
            return Err(format!("{filename} worktree.directory must not contain '..'."));
        }
    }
    cfg.source_file = Some(filename.to_owned());
    cfg.sha256 = Some(digest);
    Ok(Some(cfg))
}

fn safe_relative_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Empty path in misty.json worktree file list.".into());
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return Err(format!("Path `{trimmed}` in misty.json must be relative."));
    }
    for component in path.components() {
        if matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(format!(
                "Path `{trimmed}` in misty.json must not escape the repository root."
            ));
        }
    }
    Ok(path.to_path_buf())
}

fn copy_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)
            .map_err(|e| format!("Couldn't create directory {}: {e}", dst.display()))?;
        for entry in std::fs::read_dir(src)
            .map_err(|e| format!("Couldn't read directory {}: {e}", src.display()))?
        {
            let entry = entry.map_err(|e| e.to_string())?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
        return Ok(());
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Couldn't create parent {}: {e}", parent.display()))?;
    }
    std::fs::copy(src, dst)
        .map(|_| ())
        .map_err(|e| format!("Couldn't copy {} -> {}: {e}", src.display(), dst.display()))
}

fn create_symlink(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Couldn't create parent {}: {e}", parent.display()))?;
    }
    if dst.exists() || dst.symlink_metadata().is_ok() {
        if dst.is_dir() && !dst.symlink_metadata().map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            let _ = std::fs::remove_dir_all(dst);
        } else {
            let _ = std::fs::remove_file(dst);
        }
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(src, dst).map_err(|e| {
            format!(
                "Couldn't symlink {} -> {}: {e}",
                src.display(),
                dst.display()
            )
        })
    }
    #[cfg(not(unix))]
    {
        copy_recursive(src, dst)
    }
}

fn run_shell_script(folder: &Path, script_name: &str, command: &str) -> Result<String, String> {
    #[cfg(windows)]
    let output = Command::new("cmd")
        .args(["/C", command])
        .current_dir(folder)
        .output();
    #[cfg(not(windows))]
    let output = Command::new("sh")
        .args(["-c", command])
        .current_dir(folder)
        .output();

    let output = output.map_err(|err| format!("Couldn't run `{script_name}`: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("`{script_name}` exited with {}", output.status)
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Automatically applies `misty.json` worktree creation hooks:
/// `worktree.copyFiles`, `worktree.symlinkFiles`, and `scripts.setup`.
pub fn apply_worktree_create_hooks(
    repo_root: &Path,
    worktree_path: &Path,
) -> Result<MistyJsonHookReport, String> {
    let mut report = MistyJsonHookReport::default();
    let Some(cfg) = read_config(&repo_root.to_string_lossy())? else {
        return Ok(report);
    };

    for raw in &cfg.worktree.copy_files {
        let rel = safe_relative_path(raw)?;
        let src = repo_root.join(&rel);
        if !src.exists() {
            continue;
        }
        let dst = worktree_path.join(&rel);
        copy_recursive(&src, &dst)?;
        report.copied_files.push(raw.clone());
    }

    for raw in &cfg.worktree.symlink_files {
        let rel = safe_relative_path(raw)?;
        let src = repo_root.join(&rel);
        if !src.exists() {
            continue;
        }
        let dst = worktree_path.join(&rel);
        create_symlink(&src, &dst)?;
        report.symlinked_files.push(raw.clone());
    }

    if let Some(setup_cmd) = cfg
        .scripts
        .setup
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        verify_script_trust(repo_root, &cfg)?;
        report.setup_output = Some(run_shell_script(worktree_path, "setup", setup_cmd)?);
    }

    if cfg.keep_default_branch_current {
        start_keep_default_branch_current(repo_root.to_path_buf(), 300);
    }

    Ok(report)
}

/// Automatically applies `misty.json` settle hooks:
/// `scripts.settle`, `cleanup.removeOnSettle`, and `cleanup.autoPruneMerged`.
pub fn apply_worktree_settle_hooks(
    repo_root: &Path,
    worktree_path: &Path,
) -> Result<MistyJsonHookReport, String> {
    let mut report = MistyJsonHookReport::default();
    let (cfg_root, cfg) = if let Some(c) = read_config(&repo_root.to_string_lossy())? {
        (repo_root, c)
    } else if let Some(c) = read_config(&worktree_path.to_string_lossy())? {
        (worktree_path, c)
    } else {
        return Ok(report);
    };

    if let Some(settle_cmd) = cfg
        .scripts
        .settle
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        verify_script_trust(cfg_root, &cfg)?;
        let run_dir = if worktree_path.is_dir() {
            worktree_path
        } else {
            repo_root
        };
        report.settle_output = Some(run_shell_script(run_dir, "settle", settle_cmd)?);
    }

    if cfg.cleanup.remove_on_settle && worktree_path != repo_root && worktree_path.exists() {
        let output = Command::new("git")
            .args([
                "worktree",
                "remove",
                "--force",
                &worktree_path.to_string_lossy(),
            ])
            .current_dir(repo_root)
            .output()
            .map_err(|err| format!("Couldn't remove worktree: {err}"))?;
        if output.status.success() {
            report.removed_worktree = true;
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if stderr.is_empty() {
                format!("`git worktree remove` exited with {}", output.status)
            } else {
                stderr
            });
        }
    }

    if cfg.cleanup.auto_prune_merged {
        let output = Command::new("git")
            .args(["worktree", "prune"])
            .current_dir(repo_root)
            .output()
            .map_err(|err| format!("Couldn't run git worktree prune: {err}"))?;
        if output.status.success() {
            report.pruned = true;
        }
    }

    Ok(report)
}

/// Fetches remotes and fast-forwards the default branch when `keepDefaultBranchCurrent` is enabled.
pub fn sync_default_branch(folder: &Path) -> Result<Option<String>, String> {
    let Some(cfg) = read_config(&folder.to_string_lossy())? else {
        return Ok(None);
    };
    if !cfg.keep_default_branch_current {
        return Ok(None);
    }
    let output = Command::new("git")
        .args(["fetch", "--prune"])
        .current_dir(folder)
        .output()
        .map_err(|err| format!("Couldn't run git fetch: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("`git fetch --prune` exited with {}", output.status)
        } else {
            stderr
        });
    }
    // Attempt a safe fast-forward of the default branch ref if not checked out or if clean.
    let head_ref = Command::new("git")
        .args(["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
        .current_dir(folder)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_else(|| "origin/main".to_owned());
    if let Some(branch) = head_ref.strip_prefix("origin/") {
        let _ = Command::new("git")
            .args(["fetch", "origin", &format!("{branch}:{branch}")])
            .current_dir(folder)
            .output();
    }
    Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()))
}

/// Spawns a deduplicated background task that periodically syncs the repo's default branch
/// while `keepDefaultBranchCurrent` remains true in `misty.json`.
pub fn start_keep_default_branch_current(repo_root: PathBuf, interval_secs: u64) {
    let canonical = repo_root.canonicalize().unwrap_or(repo_root);
    {
        let mut watchers = SYNC_WATCHERS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !watchers.insert(canonical.clone()) {
            return;
        }
    }
    let period = Duration::from_secs(interval_secs.max(30));
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            loop {
                tokio::time::sleep(period).await;
                let dir = canonical.clone();
                let keep = tokio::task::spawn_blocking(move || sync_default_branch(&dir))
                    .await
                    .ok()
                    .and_then(|res| res.ok())
                    .flatten()
                    .is_some();
                if !keep {
                    let mut watchers = SYNC_WATCHERS
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    watchers.remove(&canonical);
                    break;
                }
            }
        });
    }
}

#[tauri::command]
pub async fn project_misty_json_read(folder: String) -> Result<Option<MistyJsonConfig>, String> {
    tokio::task::spawn_blocking(move || {
        let cfg = read_config(&folder)?;
        if cfg.as_ref().is_some_and(|c| c.keep_default_branch_current) {
            start_keep_default_branch_current(PathBuf::from(&folder), 300);
        }
        Ok(cfg)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn project_misty_json_run(folder: String, script: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cfg = read_config(&folder)?
            .ok_or_else(|| "No misty.json found in that folder.".to_owned())?;
        if script == "cleanup" {
            let output = Command::new("git")
                .args(["worktree", "prune"])
                .current_dir(&folder)
                .output()
                .map_err(|err| format!("Couldn't run git worktree prune: {err}"))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                return Err(if stderr.is_empty() {
                    format!("`git worktree prune` exited with {}", output.status)
                } else {
                    stderr
                });
            }
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        if script == "sync-default-branch" {
            return sync_default_branch(Path::new(&folder))?
                .ok_or_else(|| "keepDefaultBranchCurrent is not enabled in misty.json.".into());
        }
        let command = match script.as_str() {
            "setup" => cfg.scripts.setup.clone(),
            "dev" => cfg.scripts.dev.clone(),
            "settle" => cfg.scripts.settle.clone(),
            other => cfg.custom_scripts.get(other).cloned(),
        }
        .ok_or_else(|| format!("Config has no `{script}` script."))?;
        verify_script_trust(Path::new(&folder), &cfg)?;
        run_shell_script(Path::new(&folder), &script, &command)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn project_misty_json_on_worktree_create(
    repo_root: String,
    worktree_path: String,
) -> Result<MistyJsonHookReport, String> {
    tokio::task::spawn_blocking(move || {
        apply_worktree_create_hooks(Path::new(&repo_root), Path::new(&worktree_path))
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn project_misty_json_on_worktree_settle(
    repo_root: String,
    worktree_path: String,
) -> Result<MistyJsonHookReport, String> {
    tokio::task::spawn_blocking(move || {
        apply_worktree_settle_hooks(Path::new(&repo_root), Path::new(&worktree_path))
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn project_misty_json_sync_default_branch(folder: String) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || sync_default_branch(Path::new(&folder)))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub fn project_misty_json_trust(
    webview: tauri::Webview,
    folder: String,
    file: String,
    sha256: String,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    trust_repo_script(Path::new(&folder), &file, &sha256)
}

#[tauri::command]
pub fn project_misty_json_trust_revoke(
    webview: tauri::Webview,
    folder: String,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    revoke_repo_script_trust(Path::new(&folder))
}

#[tauri::command]
pub fn project_misty_json_trust_check(
    folder: String,
    file: String,
    sha256: String,
) -> bool {
    is_repo_script_trusted(Path::new(&folder), &file, &sha256)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktree_create_hooks_copy_symlink_and_run_setup() {
        let scratch = std::env::temp_dir().join(format!("misty-json-{}", uuid::Uuid::new_v4()));
        let repo = scratch.join("repo");
        let wt = scratch.join("wt");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(repo.join(".env.local"), "SECRET=1\n").unwrap();
        std::fs::write(repo.join("shared.txt"), "linked\n").unwrap();
        std::fs::write(
            repo.join("misty.json"),
            r#"{
                "worktree": {
                    "copyFiles": [".env.local"],
                    "symlinkFiles": ["shared.txt"]
                },
                "scripts": {
                    "setup": "echo setup-ok"
                }
            }"#,
        )
        .unwrap();

        // Untrusted config must be rejected before running setup script.
        assert!(apply_worktree_create_hooks(&repo, &wt).is_err());

        let cfg = read_config(&repo.to_string_lossy()).unwrap().unwrap();
        trust_repo_script(
            &repo,
            cfg.source_file.as_deref().unwrap(),
            cfg.sha256.as_deref().unwrap(),
        )
        .unwrap();

        let report = apply_worktree_create_hooks(&repo, &wt).unwrap();
        assert_eq!(report.copied_files, vec![".env.local"]);
        assert_eq!(report.symlinked_files, vec!["shared.txt"]);
        assert_eq!(
            std::fs::read_to_string(wt.join(".env.local")).unwrap(),
            "SECRET=1\n"
        );
        assert_eq!(
            std::fs::read_to_string(wt.join("shared.txt")).unwrap(),
            "linked\n"
        );
        assert!(report
            .setup_output
            .as_deref()
            .unwrap_or("")
            .contains("setup-ok"));
        let _ = revoke_repo_script_trust(&repo);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    #[test]
    fn rejects_parent_traversal_in_copy_files() {
        assert!(safe_relative_path("../secret").is_err());
        assert!(safe_relative_path("/etc/passwd").is_err());
        assert!(safe_relative_path(".env.local").is_ok());
    }

    #[test]
    fn reads_orca_yaml_and_tracks_sha256_changes() {
        let scratch = std::env::temp_dir().join(format!("misty-orca-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&scratch).unwrap();
        std::fs::write(
            scratch.join("orca.yaml"),
            "scripts:\n  setup: echo hi\n  lint: npm run lint\n",
        )
        .unwrap();
        let first = read_config(&scratch.to_string_lossy()).unwrap().unwrap();
        assert_eq!(first.source_file.as_deref(), Some("orca.yaml"));
        assert_eq!(first.scripts.setup.as_deref(), Some("echo hi"));
        assert_eq!(
            first.custom_scripts.get("lint").map(String::as_str),
            Some("npm run lint")
        );
        let hash1 = first.sha256.clone().unwrap();
        assert_eq!(hash1.len(), 64);

        std::fs::write(
            scratch.join("orca.yaml"),
            "scripts:\n  setup: echo changed\n",
        )
        .unwrap();
        let second = read_config(&scratch.to_string_lossy()).unwrap().unwrap();
        assert_ne!(second.sha256.as_deref(), Some(hash1.as_str()));
        let _ = std::fs::remove_dir_all(&scratch);
    }

    #[test]
    fn reads_t3_json_scripts() {
        let scratch = std::env::temp_dir().join(format!("misty-t3-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&scratch).unwrap();
        std::fs::write(
            scratch.join("t3.json"),
            r#"{"scripts":[{"name":"dev","command":"npm run dev"},{"name":"test","command":"npm test"}]}"#,
        )
        .unwrap();
        let cfg = read_config(&scratch.to_string_lossy()).unwrap().unwrap();
        assert_eq!(cfg.source_file.as_deref(), Some("t3.json"));
        assert_eq!(cfg.scripts.dev.as_deref(), Some("npm run dev"));
        assert_eq!(
            cfg.custom_scripts.get("test").map(String::as_str),
            Some("npm test")
        );
        let _ = std::fs::remove_dir_all(&scratch);
    }
}
