//! What a repository's `misty.json` asks for: scripts to run, and how to set up its worktrees. A
//! script runs only on a computer where the person allowed that version of the file.

use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[path = "repo_scripts_ops.rs"]
mod ops;
pub use ops::{
    read_agent_worktree_policy, run_worktree_setup_streaming, write_agent_worktree_policy,
    write_scripts_config, AgentWorktreePolicy, MistyJsonScriptsByOs, OsScriptOverride,
    SetupStreamOutcome,
};

/// Maximum time a repository settle/cleanup script may run before removal.
pub const SETTLE_SCRIPT_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_SCRIPT_OUTPUT_BYTES: usize = 64 * 1024;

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
    pub scripts_by_os: MistyJsonScriptsByOs,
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

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SettleScriptOutcome {
    pub ran: bool,
    pub trusted: bool,
    pub needs_trust: bool,
    pub timed_out: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub error: Option<String>,
    pub source_file: Option<String>,
    pub sha256: Option<String>,
    pub command: Option<String>,
    pub config_root: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SettleScriptInfo {
    pub has_settle: bool,
    pub trusted: bool,
    pub source_file: Option<String>,
    pub sha256: Option<String>,
    pub command: Option<String>,
    pub config_root: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoCleanupPolicy {
    pub enabled: bool,
    pub max_worktree_age_days: Option<u32>,
    pub auto_prune_merged: bool,
    pub cleanup_rules: Vec<String>,
    pub branch_prefix: Option<String>,
    pub source_file: Option<String>,
    pub sha256: Option<String>,
    pub trusted: bool,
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

fn valid_branch_prefix_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment.len() <= 100
        && !segment.starts_with('-')
        && !segment.starts_with('.')
        && !segment.ends_with('.')
        && !segment.ends_with(".lock")
        && !segment.contains("..")
        && segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

pub fn sanitize_branch_prefix(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some(String::new());
    }
    let normalized = trimmed.trim_end_matches('/');
    if normalized.is_empty() || normalized.len() > 99 || normalized.starts_with('/') {
        return None;
    }
    if normalized.split('/').all(valid_branch_prefix_segment) {
        Some(normalized.to_owned())
    } else {
        None
    }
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
    let mut raw_val: serde_json::Value =
        serde_json::from_str(&raw).map_err(|err| format!("Invalid misty.json: {err}"))?;
    let scripts_by_os = ops::extract_and_resolve_scripts(&mut raw_val);
    let mut cfg: MistyJsonConfig =
        serde_json::from_value(raw_val).map_err(|err| format!("Invalid misty.json: {err}"))?;
    cfg.scripts_by_os = scripts_by_os;
    if let Some(ref dir) = cfg.worktree.directory {
        if dir.contains("..") {
            return Err(format!(
                "{filename} worktree.directory must not contain '..'."
            ));
        }
    }
    if let Some(ref raw_prefix) = cfg.worktree.branch_prefix {
        cfg.worktree.branch_prefix = sanitize_branch_prefix(raw_prefix);
    }
    cfg.source_file = Some(filename.to_owned());
    cfg.sha256 = Some(digest);
    Ok(Some(cfg))
}

/// Evaluates a repository's `misty.json` cleanup settings together with the user's preferences.
pub fn effective_cleanup_policy(
    repo_root: &Path,
    user_enabled: bool,
    user_max_age_days: u32,
) -> RepoCleanupPolicy {
    let cfg = match read_config(&repo_root.to_string_lossy()) {
        Ok(Some(cfg)) => cfg,
        _ => {
            return RepoCleanupPolicy {
                enabled: user_enabled,
                max_worktree_age_days: if user_enabled {
                    Some(user_max_age_days.clamp(1, 365))
                } else {
                    None
                },
                ..RepoCleanupPolicy::default()
            };
        }
    };
    let trusted = verify_script_trust(repo_root, &cfg).is_ok();
    let repo_age = if trusted {
        cfg.cleanup.max_worktree_age_days.map(|d| d.clamp(1, 365))
    } else {
        None
    };
    let repo_requests_cleanup = trusted && cfg.cleanup.auto_prune_merged && repo_age.is_some();
    let enabled = user_enabled || repo_requests_cleanup;
    let effective_days = if enabled {
        repo_age.or(Some(user_max_age_days.clamp(1, 365)))
    } else {
        repo_age
    };
    RepoCleanupPolicy {
        enabled,
        max_worktree_age_days: effective_days,
        auto_prune_merged: trusted && cfg.cleanup.auto_prune_merged,
        cleanup_rules: if trusted {
            cfg.cleanup_rules
        } else {
            Vec::new()
        },
        branch_prefix: cfg.worktree.branch_prefix,
        source_file: cfg.source_file,
        sha256: cfg.sha256,
        trusted,
    }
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

struct BoundedDrain {
    bytes: Arc<Mutex<Vec<u8>>>,
    reader: std::thread::JoinHandle<()>,
}

impl BoundedDrain {
    fn start(source: Option<impl Read + Send + 'static>) -> Self {
        let bytes: Arc<Mutex<Vec<u8>>> = Arc::default();
        let sink = bytes.clone();
        let reader = std::thread::spawn(move || {
            let Some(mut source) = source else { return };
            let mut chunk = [0u8; 8 * 1024];
            while let Ok(count) = source.read(&mut chunk) {
                if count == 0 {
                    break;
                }
                let mut buf = sink.lock().unwrap_or_else(|e| e.into_inner());
                if buf.len() < MAX_SCRIPT_OUTPUT_BYTES {
                    let room = MAX_SCRIPT_OUTPUT_BYTES - buf.len();
                    buf.extend_from_slice(&chunk[..count.min(room)]);
                }
            }
        });
        Self { bytes, reader }
    }

    fn finish(self) -> String {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !self.reader.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        let raw = std::mem::take(&mut *self.bytes.lock().unwrap_or_else(|e| e.into_inner()));
        String::from_utf8_lossy(&raw).into_owned()
    }
}

struct ScriptExecution {
    exit_code: Option<i32>,
    timed_out: bool,
    stdout: String,
    stderr: String,
}

fn spawn_shell_script(folder: &Path, command: &str) -> Result<Child, std::io::Error> {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c.env("PATH", crate::project::search_path::search_path());
        c
    };
    cmd.current_dir(folder)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

fn run_shell_script_with_timeout(
    folder: &Path,
    script_name: &str,
    command: &str,
    timeout: Duration,
) -> Result<ScriptExecution, String> {
    let mut child = spawn_shell_script(folder, command)
        .map_err(|err| format!("Couldn't run `{script_name}`: {err}"))?;
    let stdout = BoundedDrain::start(child.stdout.take());
    let stderr = BoundedDrain::start(child.stderr.take());
    let deadline = Instant::now() + timeout;
    let mut pause = Duration::from_millis(2);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return Ok(ScriptExecution {
                    exit_code: status.code(),
                    timed_out: false,
                    stdout: stdout.finish(),
                    stderr: stderr.finish(),
                });
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Ok(ScriptExecution {
                        exit_code: None,
                        timed_out: true,
                        stdout: stdout.finish(),
                        stderr: stderr.finish(),
                    });
                }
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(25));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Couldn't wait for `{script_name}`: {err}"));
            }
        }
    }
}

fn run_shell_script(folder: &Path, script_name: &str, command: &str) -> Result<String, String> {
    let child = spawn_shell_script(folder, command)
        .map_err(|err| format!("Couldn't run `{script_name}`: {err}"))?;
    let output = child
        .wait_with_output()
        .map_err(|err| format!("Couldn't run `{script_name}`: {err}"))?;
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

fn resolve_settle_config(
    repo_root: &Path,
    worktree_path: &Path,
) -> Result<Option<(PathBuf, MistyJsonConfig, String)>, String> {
    let candidate = if worktree_path.is_dir() {
        if let Some(cfg) = read_config(&worktree_path.to_string_lossy())? {
            Some((worktree_path.to_path_buf(), cfg))
        } else {
            read_config(&repo_root.to_string_lossy())?.map(|cfg| (repo_root.to_path_buf(), cfg))
        }
    } else {
        read_config(&repo_root.to_string_lossy())?.map(|cfg| (repo_root.to_path_buf(), cfg))
    };
    let Some((cfg_root, cfg)) = candidate else {
        return Ok(None);
    };
    let Some(cmd) = cfg
        .scripts
        .settle
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
    else {
        return Ok(None);
    };
    Ok(Some((cfg_root, cfg, cmd)))
}

fn is_settle_trusted(repo_root: &Path, cfg_root: &Path, cfg: &MistyJsonConfig) -> bool {
    let Some(file) = cfg.source_file.as_deref().filter(|s| !s.is_empty()) else {
        return false;
    };
    let Some(sha) = cfg.sha256.as_deref().filter(|s| valid_sha256_hex(s)) else {
        return false;
    };
    is_repo_script_trusted(cfg_root, file, sha) || is_repo_script_trusted(repo_root, file, sha)
}

/// Inspects whether a worktree/repository defines a `settle` script and whether its SHA-256 is trusted.
pub fn inspect_settle_script(repo_root: &Path, worktree_path: &Path) -> SettleScriptInfo {
    let Ok(Some((cfg_root, cfg, command))) = resolve_settle_config(repo_root, worktree_path) else {
        return SettleScriptInfo::default();
    };
    let trusted = is_settle_trusted(repo_root, &cfg_root, &cfg);
    SettleScriptInfo {
        has_settle: true,
        trusted,
        source_file: cfg.source_file,
        sha256: cfg.sha256,
        command: Some(command),
        config_root: Some(cfg_root.to_string_lossy().into_owned()),
    }
}

/// Runs a repository/worktree `scripts.settle` cleanup hook with a strict timeout, enforcing SHA-256 trust.
pub fn run_worktree_settle_script(
    repo_root: &Path,
    worktree_path: &Path,
    timeout: Duration,
) -> Result<SettleScriptOutcome, String> {
    // The script itself is approved, but what it starts in this folder could have been changed by the chat's computer.
    if super::git::is_from_own_computer(worktree_path) {
        return Ok(SettleScriptOutcome {
            ran: false,
            trusted: true,
            ..SettleScriptOutcome::default()
        });
    }
    let Some((cfg_root, cfg, command)) = resolve_settle_config(repo_root, worktree_path)? else {
        return Ok(SettleScriptOutcome {
            ran: false,
            trusted: true,
            ..SettleScriptOutcome::default()
        });
    };
    let config_root = Some(cfg_root.to_string_lossy().into_owned());
    let trusted = is_settle_trusted(repo_root, &cfg_root, &cfg);
    if !trusted {
        let file = cfg.source_file.as_deref().unwrap_or("misty.json");
        return Ok(SettleScriptOutcome {
            ran: false,
            trusted: false,
            needs_trust: true,
            error: Some(format!(
                "Repository cleanup script in `{file}` is not trusted for this SHA-256 digest. Review and trust it before running."
            )),
            source_file: cfg.source_file,
            sha256: cfg.sha256,
            command: Some(command),
            config_root,
            ..SettleScriptOutcome::default()
        });
    }
    let run_dir = if worktree_path.is_dir() {
        worktree_path
    } else {
        repo_root
    };
    let exec = run_shell_script_with_timeout(run_dir, "settle", &command, timeout)?;
    let error = if exec.timed_out {
        Some(format!(
            "Cleanup script timed out after {} seconds.",
            timeout.as_secs()
        ))
    } else if exec.exit_code != Some(0) {
        let trimmed = exec.stderr.trim();
        Some(if !trimmed.is_empty() {
            trimmed.to_owned()
        } else if let Some(code) = exec.exit_code {
            format!("Cleanup script exited with status {code}.")
        } else {
            "Cleanup script stopped unexpectedly.".to_owned()
        })
    } else {
        None
    };
    Ok(SettleScriptOutcome {
        ran: true,
        trusted: true,
        needs_trust: false,
        timed_out: exec.timed_out,
        exit_code: exec.exit_code,
        stdout: exec.stdout,
        stderr: exec.stderr,
        error,
        source_file: cfg.source_file,
        sha256: cfg.sha256,
        command: Some(command),
        config_root,
    })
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
    let cfg = if let Some(c) = read_config(&repo_root.to_string_lossy())? {
        c
    } else if let Some(c) = read_config(&worktree_path.to_string_lossy())? {
        c
    } else {
        return Ok(report);
    };

    let settle = run_worktree_settle_script(repo_root, worktree_path, SETTLE_SCRIPT_TIMEOUT)?;
    if settle.needs_trust {
        return Err(settle.error.unwrap_or_else(|| {
            "Repository script config is not trusted for this SHA-256 digest.".into()
        }));
    }
    if settle.ran {
        if let Some(err) = settle.error {
            return Err(err);
        }
        report.settle_output = Some(settle.stdout);
    }

    if cfg.cleanup.remove_on_settle && worktree_path != repo_root && worktree_path.exists() {
        if has_unsaved_work(worktree_path).unwrap_or(true) {
            return Err(format!(
                "{} has unsaved work, so the folder was kept. Commit or move that work, then settle it again.",
                worktree_path.display()
            ));
        }
        let output = Command::new("git")
            .args(["worktree", "remove", "--"])
            .arg(worktree_path)
            .env("GIT_TERMINAL_PROMPT", "0")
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
            .env("GIT_TERMINAL_PROMPT", "0")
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
    if script == "settle" {
        let exec = run_shell_script_with_timeout(folder, script, &command, SETTLE_SCRIPT_TIMEOUT)?;
        if exec.timed_out {
            return Err(format!(
                "Cleanup script timed out after {} seconds.",
                SETTLE_SCRIPT_TIMEOUT.as_secs()
            ));
        }
        if exec.exit_code != Some(0) {
            let trimmed = exec.stderr.trim();
            return Err(if !trimmed.is_empty() {
                trimmed.to_owned()
            } else if let Some(code) = exec.exit_code {
                format!("`{script}` exited with status {code}")
            } else {
                format!("`{script}` stopped unexpectedly")
            });
        }
        return Ok(exec.stdout);
    }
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
