//! What a repository's `misty.json` asks for: scripts to run, and how to set up its worktrees. A
//! script runs only on a computer where the person allowed that version of the file.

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
    crate::files::paths::misty_home_dir().map(|home| home.join("script_trust.json"))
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
            .and_then(|raw| {
                serde_json::from_str::<BTreeMap<String, NativeScriptTrustRecord>>(&raw).ok()
            })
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
    std::fs::write(&tmp, &bytes).map_err(|e| format!("Couldn't write script trust file: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Couldn't save script trust file: {e}"))?;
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

pub fn read_config(folder: &str) -> Result<Option<MistyJsonConfig>, String> {
    let filename = "misty.json";
    let file = Path::new(folder).join(filename);
    if !file.is_file() {
        return Ok(None);
    }
    let raw =
        std::fs::read_to_string(&file).map_err(|err| format!("Couldn't read {filename}: {err}"))?;
    let digest = sha256_hex(raw.as_bytes());
    let mut cfg: MistyJsonConfig =
        serde_json::from_str(&raw).map_err(|err| format!("Invalid misty.json: {err}"))?;
    if let Some(ref dir) = cfg.worktree.directory {
        if dir.contains("..") {
            return Err(format!(
                "{filename} worktree.directory must not contain '..'."
            ));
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

/// Where `relative` is in `root`, unless a folder on the way there is a link and so leads elsewhere.
fn unlinked(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    let mut place = root.to_path_buf();
    for part in relative.parent().into_iter().flat_map(Path::components) {
        place.push(part);
        if place
            .symlink_metadata()
            .is_ok_and(|meta| meta.file_type().is_symlink())
        {
            return Err(format!(
                "{} is a link, so what misty.json names inside it wasn't copied.",
                place.display()
            ));
        }
    }
    Ok(root.join(relative))
}

#[cfg(unix)]
fn link_to(src: &Path, dst: &Path) -> Result<(), String> {
    std::os::unix::fs::symlink(src, dst).map_err(|e| {
        format!(
            "Couldn't symlink {} -> {}: {e}",
            src.display(),
            dst.display()
        )
    })
}

fn has_item(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Copies an item and what is in it. A link is never followed: the copy is a link to the original.
fn copy_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    let kind = src
        .symlink_metadata()
        .map_err(|e| format!("Couldn't read {}: {e}", src.display()))?
        .file_type();
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Couldn't create parent {}: {e}", parent.display()))?;
    }
    if dst
        .symlink_metadata()
        .is_ok_and(|meta| meta.file_type().is_symlink())
    {
        return Err(format!(
            "{} is a link, so nothing was copied over it.",
            dst.display()
        ));
    }
    if kind.is_symlink() {
        #[cfg(unix)]
        if !has_item(dst) {
            return link_to(src, dst);
        }
        return Ok(());
    }
    if kind.is_dir() {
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
    if !kind.is_file() {
        return Ok(());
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
    if let Ok(meta) = dst.symlink_metadata() {
        if meta.is_dir() {
            let _ = std::fs::remove_dir_all(dst);
        } else {
            let _ = std::fs::remove_file(dst);
        }
    }
    #[cfg(unix)]
    {
        link_to(src, dst)
    }
    #[cfg(not(unix))]
    {
        copy_recursive(src, dst)
    }
}

/// Whether a worktree holds changes or new files that no commit has.
pub fn has_unsaved_work(worktree: &Path) -> Result<bool, String> {
    let output = Command::new("git")
        .args([
            "-c",
            "core.fsmonitor=false",
            "status",
            "--porcelain",
            "--untracked-files=normal",
        ])
        .env("GIT_TERMINAL_PROMPT", "0")
        .current_dir(worktree)
        .output()
        .map_err(|err| format!("Couldn't look for unsaved work: {err}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(!output.stdout.is_empty())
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
        .env("PATH", crate::project::search_path::search_path())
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
        let src = unlinked(repo_root, &rel)?;
        if !has_item(&src) {
            continue;
        }
        let dst = unlinked(worktree_path, &rel)?;
        copy_recursive(&src, &dst)?;
        report.copied_files.push(raw.clone());
    }

    for raw in &cfg.worktree.symlink_files {
        let rel = safe_relative_path(raw)?;
        let src = unlinked(repo_root, &rel)?;
        if !src.exists() {
            continue;
        }
        let dst = unlinked(worktree_path, &rel)?;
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
        if has_unsaved_work(worktree_path).unwrap_or(true) {
            return Err(format!(
                "{} has unsaved work, so the folder was kept. Commit or move that work, then settle it again.",
                worktree_path.display()
            ));
        }
        let output = Command::new("git")
            .args(["worktree", "remove", &worktree_path.to_string_lossy()])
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

/// `read_config`, which also keeps the default branch current when the repository asks for that.
pub fn read(folder: &Path) -> Result<Option<MistyJsonConfig>, String> {
    let cfg = read_config(&folder.to_string_lossy())?;
    if cfg.as_ref().is_some_and(|c| c.keep_default_branch_current) {
        start_keep_default_branch_current(folder.to_path_buf(), 300);
    }
    Ok(cfg)
}

/// Runs one of the repository's scripts. Those it wrote itself have to be allowed first.
pub fn run(folder: &Path, script: &str) -> Result<String, String> {
    let cfg = read_config(&folder.to_string_lossy())?
        .ok_or_else(|| "No misty.json found in that folder.".to_owned())?;
    if script == "cleanup" {
        let output = Command::new("git")
            .args(["worktree", "prune"])
            .current_dir(folder)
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
        return sync_default_branch(folder)?
            .ok_or_else(|| "keepDefaultBranchCurrent is not enabled in misty.json.".into());
    }
    let command = match script {
        "setup" => cfg.scripts.setup.clone(),
        "dev" => cfg.scripts.dev.clone(),
        "settle" => cfg.scripts.settle.clone(),
        other => cfg.custom_scripts.get(other).cloned(),
    }
    .ok_or_else(|| format!("Config has no `{script}` script."))?;
    verify_script_trust(folder, &cfg)?;
    run_shell_script(folder, script, &command)
}

/// Allows the scripts another device showed the person, when the file still is what it showed.
pub(crate) fn trust_as_shown(folder: &Path, file: &str, sha256: &str) -> Result<(), String> {
    let now = read_config(&folder.to_string_lossy())?;
    if now.and_then(|cfg| cfg.sha256).as_deref() != Some(sha256) {
        return Err("The repository's scripts changed. Look at them again.".into());
    }
    trust_repo_script(folder, file, sha256)
}

/// Sets up a new worktree, which has to be one of this repository's.
pub(crate) fn set_up_worktree(root: &Path, worktree: &str) -> Result<MistyJsonHookReport, String> {
    const DENIED: &str = "That isn't a worktree of this repository.";
    let real = |path: &str| Path::new(path).canonicalize().ok();
    let asked = real(worktree).ok_or(DENIED)?;
    let known = crate::project::git_worktree::git_worktree_list(root)?
        .iter()
        .any(|tree| !tree.main && real(&tree.path).as_ref() == Some(&asked));
    if !known {
        return Err(DENIED.into());
    }
    apply_worktree_create_hooks(root, &asked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_traversal_in_copy_files() {
        assert!(safe_relative_path("../secret").is_err());
        assert!(safe_relative_path("/etc/passwd").is_err());
        assert!(safe_relative_path(".env.local").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn copying_into_a_worktree_never_follows_a_link() {
        let root = tempfile::tempdir().unwrap();
        let (repo, tree, outside) = (
            root.path().join("repo"),
            root.path().join("tree"),
            root.path().join("outside"),
        );
        for folder in [&repo, &tree, &outside] {
            std::fs::create_dir(folder).unwrap();
        }
        std::fs::write(outside.join("private.txt"), "private").unwrap();
        std::fs::write(repo.join("own.txt"), "own").unwrap();
        std::os::unix::fs::symlink(&outside, repo.join("away")).unwrap();
        std::fs::write(
            repo.join("misty.json"),
            r#"{"worktree":{"copyFiles":["own.txt","away"]}}"#,
        )
        .unwrap();
        apply_worktree_create_hooks(&repo, &tree).unwrap();
        assert_eq!(
            std::fs::read_to_string(tree.join("own.txt")).unwrap(),
            "own"
        );
        let copied = tree.join("away").symlink_metadata().unwrap();
        assert!(copied.file_type().is_symlink());

        std::fs::write(
            repo.join("misty.json"),
            r#"{"worktree":{"copyFiles":["away/private.txt"]}}"#,
        )
        .unwrap();
        assert!(apply_worktree_create_hooks(&repo, &tree).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_the_worktree_is_never_cleared_through() {
        let root = tempfile::tempdir().unwrap();
        let (repo, tree, outside) = (
            root.path().join("repo"),
            root.path().join("tree"),
            root.path().join("outside"),
        );
        std::fs::create_dir_all(repo.join("cache/inner")).unwrap();
        std::fs::create_dir_all(outside.join("inner")).unwrap();
        std::fs::create_dir(&tree).unwrap();
        std::fs::write(outside.join("inner/keep.txt"), "keep").unwrap();
        std::os::unix::fs::symlink(&outside, tree.join("cache")).unwrap();
        std::fs::write(
            repo.join("misty.json"),
            r#"{"worktree":{"symlinkFiles":["cache/inner"]}}"#,
        )
        .unwrap();
        assert!(apply_worktree_create_hooks(&repo, &tree).is_err());
        assert!(outside.join("inner/keep.txt").exists());
    }

    #[test]
    fn settling_keeps_a_worktree_with_unsaved_work() {
        let root = tempfile::tempdir().unwrap();
        let (repo, tree) = (root.path().join("repo"), root.path().join("tree"));
        std::fs::create_dir(&repo).unwrap();
        let git = |args: &[&str]| {
            let done = Command::new("git")
                .args(["-c", "user.name=A", "-c", "user.email=a@example.com"])
                .args(args)
                .current_dir(&repo)
                .output()
                .unwrap();
            assert!(done.status.success(), "{args:?}");
        };
        git(&["init", "-q"]);
        std::fs::write(
            repo.join("misty.json"),
            r#"{"cleanup":{"removeOnSettle":true}}"#,
        )
        .unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "first"]);
        git(&["worktree", "add", "-qb", "side", &tree.to_string_lossy()]);
        std::fs::write(tree.join("new.txt"), "unsaved").unwrap();
        assert!(apply_worktree_settle_hooks(&repo, &tree).is_err());
        assert!(tree.join("new.txt").exists());
        std::fs::remove_file(tree.join("new.txt")).unwrap();
        assert!(
            apply_worktree_settle_hooks(&repo, &tree)
                .unwrap()
                .removed_worktree
        );
    }

    #[test]
    fn reads_scripts_and_tracks_sha256_changes() {
        let scratch = std::env::temp_dir().join(format!("misty-json-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&scratch).unwrap();
        std::fs::write(
            scratch.join("misty.json"),
            r#"{"scripts":{"setup":"echo hi"},"customScripts":{"lint":"npm run lint"}}"#,
        )
        .unwrap();
        let first = read_config(&scratch.to_string_lossy()).unwrap().unwrap();
        assert_eq!(first.source_file.as_deref(), Some("misty.json"));
        assert_eq!(first.scripts.setup.as_deref(), Some("echo hi"));
        assert_eq!(
            first.custom_scripts.get("lint").map(String::as_str),
            Some("npm run lint")
        );
        let hash1 = first.sha256.clone().unwrap();
        assert_eq!(hash1.len(), 64);

        std::fs::write(
            scratch.join("misty.json"),
            r#"{"scripts":{"setup":"echo changed"}}"#,
        )
        .unwrap();
        let second = read_config(&scratch.to_string_lossy()).unwrap().unwrap();
        assert_ne!(second.sha256.as_deref(), Some(hash1.as_str()));
        let _ = std::fs::remove_dir_all(&scratch);
    }
}
