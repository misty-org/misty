use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};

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
    pub scripts: MistyJsonScripts,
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

pub fn read_config(folder: &str) -> Result<Option<MistyJsonConfig>, String> {
    let file = Path::new(folder).join("misty.json");
    if !file.is_file() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&file)
        .map_err(|err| format!("Couldn't read misty.json: {err}"))?;
    let cfg: MistyJsonConfig =
        serde_json::from_str(&raw).map_err(|err| format!("Invalid misty.json: {err}"))?;
    if let Some(ref dir) = cfg.worktree.directory {
        if dir.contains("..") {
            return Err("misty.json worktree.directory must not contain '..'.".into());
        }
    }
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
    let cfg = read_config(&repo_root.to_string_lossy())?
        .or(read_config(&worktree_path.to_string_lossy())?);
    let Some(cfg) = cfg else {
        return Ok(report);
    };

    if let Some(settle_cmd) = cfg
        .scripts
        .settle
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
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
            "setup" => cfg.scripts.setup,
            "dev" => cfg.scripts.dev,
            "settle" => cfg.scripts.settle,
            _ => return Err(format!("Unknown misty.json script: {script}")),
        }
        .ok_or_else(|| format!("misty.json has no `{script}` script."))?;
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
        let _ = std::fs::remove_dir_all(&scratch);
    }

    #[test]
    fn rejects_parent_traversal_in_copy_files() {
        assert!(safe_relative_path("../secret").is_err());
        assert!(safe_relative_path("/etc/passwd").is_err());
        assert!(safe_relative_path(".env.local").is_ok());
    }
}
