//! OS-specific script editing, visible streaming setup execution, and agent worktree policy.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{
    copy_recursive, create_symlink, has_item, read_config, safe_relative_path,
    start_keep_default_branch_current, unlinked, verify_script_trust, MistyJsonConfig,
};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OsScriptOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macos: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<String>,
}

impl OsScriptOverride {
    pub fn normalized(&self) -> Option<Self> {
        let clean = |v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let next = Self {
            default: clean(&self.default),
            macos: clean(&self.macos),
            linux: clean(&self.linux),
            windows: clean(&self.windows),
        };
        if next.default.is_none()
            && next.macos.is_none()
            && next.linux.is_none()
            && next.windows.is_none()
        {
            None
        } else {
            Some(next)
        }
    }

    pub fn resolve_for_current_os(&self) -> Option<String> {
        let os_specific = if cfg!(target_os = "macos") {
            self.macos.as_deref()
        } else if cfg!(target_os = "windows") {
            self.windows.as_deref()
        } else {
            self.linux.as_deref()
        };
        os_specific
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                self.default
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .map(str::to_owned)
    }

    pub fn to_json_value(&self) -> Option<Value> {
        let norm = self.normalized()?;
        if norm.macos.is_none() && norm.linux.is_none() && norm.windows.is_none() {
            return norm.default.map(Value::String);
        }
        let mut obj = Map::new();
        if let Some(v) = norm.default {
            obj.insert("default".into(), Value::String(v));
        }
        if let Some(v) = norm.macos {
            obj.insert("macos".into(), Value::String(v));
        }
        if let Some(v) = norm.linux {
            obj.insert("linux".into(), Value::String(v));
        }
        if let Some(v) = norm.windows {
            obj.insert("windows".into(), Value::String(v));
        }
        Some(Value::Object(obj))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MistyJsonScriptsByOs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<OsScriptOverride>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev: Option<OsScriptOverride>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settle: Option<OsScriptOverride>,
}

pub(super) fn parse_script_value(val: &Value) -> Option<OsScriptOverride> {
    match val {
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(OsScriptOverride {
                    default: Some(trimmed.to_owned()),
                    ..Default::default()
                })
            }
        }
        Value::Object(map) => {
            let pick = |keys: &[&str]| {
                keys.iter()
                    .find_map(|k| map.get(*k).and_then(Value::as_str))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            };
            OsScriptOverride {
                default: pick(&["default"]),
                macos: pick(&["macos", "darwin"]),
                linux: pick(&["linux"]),
                windows: pick(&["windows", "win32"]),
            }
            .normalized()
        }
        _ => None,
    }
}

pub(super) fn extract_and_resolve_scripts(raw_json: &mut Value) -> MistyJsonScriptsByOs {
    let mut by_os = MistyJsonScriptsByOs::default();
    let Some(scripts_obj) = raw_json.get_mut("scripts").and_then(Value::as_object_mut) else {
        return by_os;
    };
    if let Some(val) = scripts_obj.get("setup") {
        by_os.setup = parse_script_value(val);
    }
    if let Some(val) = scripts_obj.get("dev").or_else(|| scripts_obj.get("run")) {
        by_os.dev = parse_script_value(val);
    }
    if let Some(val) = scripts_obj
        .get("settle")
        .or_else(|| scripts_obj.get("archive"))
    {
        by_os.settle = parse_script_value(val);
    }

    let mut resolved = Map::new();
    if let Some(cmd) = by_os
        .setup
        .as_ref()
        .and_then(OsScriptOverride::resolve_for_current_os)
    {
        resolved.insert("setup".into(), Value::String(cmd));
    }
    if let Some(cmd) = by_os
        .dev
        .as_ref()
        .and_then(OsScriptOverride::resolve_for_current_os)
    {
        resolved.insert("dev".into(), Value::String(cmd));
    }
    if let Some(cmd) = by_os
        .settle
        .as_ref()
        .and_then(OsScriptOverride::resolve_for_current_os)
    {
        resolved.insert("settle".into(), Value::String(cmd));
    }
    *scripts_obj = resolved;
    by_os
}

/// Writes per-OS scripts into `<folder>/misty.json`, preserving all other existing fields.
pub fn write_scripts_config(
    folder: &Path,
    scripts: MistyJsonScriptsByOs,
) -> Result<MistyJsonConfig, String> {
    if !folder.is_dir() {
        return Err("Repository folder does not exist.".into());
    }
    let file = folder.join("misty.json");
    let mut root: Value = if file.is_file() {
        let raw = std::fs::read_to_string(&file)
            .map_err(|err| format!("Couldn't read misty.json: {err}"))?;
        serde_json::from_str(&raw).map_err(|err| format!("Invalid misty.json: {err}"))?
    } else {
        Value::Object(Map::new())
    };
    let Some(obj) = root.as_object_mut() else {
        return Err("misty.json must contain a JSON object.".into());
    };
    let mut scripts_map = Map::new();
    if let Some(val) = scripts
        .setup
        .as_ref()
        .and_then(OsScriptOverride::to_json_value)
    {
        scripts_map.insert("setup".into(), val);
    }
    if let Some(val) = scripts
        .dev
        .as_ref()
        .and_then(OsScriptOverride::to_json_value)
    {
        scripts_map.insert("dev".into(), val);
    }
    if let Some(val) = scripts
        .settle
        .as_ref()
        .and_then(OsScriptOverride::to_json_value)
    {
        scripts_map.insert("settle".into(), val);
    }
    if scripts_map.is_empty() {
        obj.remove("scripts");
    } else {
        obj.insert("scripts".into(), Value::Object(scripts_map));
    }
    let serialized = serde_json::to_string_pretty(&root)
        .map_err(|err| format!("Couldn't serialize misty.json: {err}"))?;
    let tmp = folder.join("misty.json.tmp");
    std::fs::write(&tmp, format!("{serialized}\n"))
        .map_err(|err| format!("Couldn't write misty.json: {err}"))?;
    std::fs::rename(&tmp, &file).map_err(|err| format!("Couldn't save misty.json: {err}"))?;
    read_config(&folder.to_string_lossy())?
        .ok_or_else(|| "Saved misty.json could not be read back.".into())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SetupStreamOutcome {
    pub ok: bool,
    pub exit_code: Option<i32>,
    pub output: String,
    pub error: Option<String>,
    pub command: Option<String>,
    pub copied_files: Vec<String>,
    pub symlinked_files: Vec<String>,
}

const MAX_STREAM_OUTPUT: usize = 128 * 1024;
/// Maximum time a repository `scripts.setup` streaming hook may run before termination.
pub const SETUP_STREAM_TIMEOUT: Duration = Duration::from_secs(300);

/// Runs copy/symlink hooks and streams `scripts.setup` output line by line to `on_chunk`.
pub fn run_worktree_setup_streaming<F>(
    repo_root: &Path,
    worktree_path: &Path,
    mut on_chunk: F,
) -> Result<SetupStreamOutcome, String>
where
    F: FnMut(String) + Send + 'static,
{
    let mut outcome = SetupStreamOutcome {
        ok: true,
        ..Default::default()
    };
    let Some(cfg) = read_config(&repo_root.to_string_lossy())? else {
        return Ok(outcome);
    };

    let setup_cmd = cfg
        .scripts
        .setup
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    if cfg.worktree.copy_files.is_empty()
        && cfg.worktree.symlink_files.is_empty()
        && setup_cmd.is_none()
    {
        return Ok(outcome);
    }

    verify_script_trust(repo_root, &cfg)?;

    for raw in &cfg.worktree.copy_files {
        let rel = safe_relative_path(raw)?;
        let src = unlinked(repo_root, &rel)?;
        if !has_item(&src) {
            continue;
        }
        let dst = unlinked(worktree_path, &rel)?;
        copy_recursive(&src, &dst)?;
        outcome.copied_files.push(raw.clone());
    }

    for raw in &cfg.worktree.symlink_files {
        let rel = safe_relative_path(raw)?;
        let src = unlinked(repo_root, &rel)?;
        if !src.exists() {
            continue;
        }
        let dst = unlinked(worktree_path, &rel)?;
        create_symlink(&src, &dst)?;
        outcome.symlinked_files.push(raw.clone());
    }

    let Some(setup_cmd) = setup_cmd else {
        return Ok(outcome);
    };

    outcome.command = Some(setup_cmd.clone());

    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", &setup_cmd]);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", &setup_cmd]);
        c.env("PATH", crate::project::search_path::search_path());
        c
    };

    let mut child = cmd
        .current_dir(worktree_path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("Couldn't start setup script: {err}"))?;

    let collected = Arc::new(Mutex::new(String::new()));
    let cb: Arc<Mutex<Box<dyn FnMut(String) + Send>>> =
        Arc::new(Mutex::new(Box::new(move |chunk: String| on_chunk(chunk))));

    let spawn_reader = |reader: Box<dyn std::io::Read + Send>| {
        let collected = collected.clone();
        let cb = cb.clone();
        std::thread::spawn(move || {
            let mut buf_reader = BufReader::new(reader);
            let mut line = String::new();
            loop {
                line.clear();
                match buf_reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        {
                            let mut out = collected.lock().unwrap_or_else(|e| e.into_inner());
                            if out.len() < MAX_STREAM_OUTPUT {
                                let room = MAX_STREAM_OUTPUT - out.len();
                                if line.len() <= room {
                                    out.push_str(&line);
                                } else {
                                    let mut end = room;
                                    while !line.is_char_boundary(end) && end > 0 {
                                        end -= 1;
                                    }
                                    out.push_str(&line[..end]);
                                }
                            }
                        }
                        if let Ok(mut f) = cb.lock() {
                            f(line.clone());
                        }
                    }
                    Err(_) => break,
                }
            }
        })
    };

    let stdout_handle = child.stdout.take().map(|s| spawn_reader(Box::new(s)));
    let stderr_handle = child.stderr.take().map(|s| spawn_reader(Box::new(s)));

    let deadline = Instant::now() + SETUP_STREAM_TIMEOUT;
    let mut pause = Duration::from_millis(5);
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(50));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Couldn't wait for setup script: {err}"));
            }
        }
    };

    let drain_deadline = Instant::now() + Duration::from_secs(2);
    for handle in [stdout_handle, stderr_handle].into_iter().flatten() {
        while !handle.is_finished() && Instant::now() < drain_deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        if handle.is_finished() {
            let _ = handle.join();
        }
    }

    let output = collected.lock().unwrap_or_else(|e| e.into_inner()).clone();
    outcome.output = output;
    if timed_out {
        outcome.exit_code = None;
        outcome.ok = false;
        outcome.error = Some(format!(
            "Setup script timed out after {} seconds.",
            SETUP_STREAM_TIMEOUT.as_secs()
        ));
    } else if let Some(status) = status {
        outcome.exit_code = status.code();
        outcome.ok = status.success();
        if !status.success() {
            outcome.error = Some(match status.code() {
                Some(code) => format!("Setup script exited with status {code}."),
                None => "Setup script stopped unexpectedly.".into(),
            });
        }
    }

    if outcome.ok && cfg.keep_default_branch_current {
        start_keep_default_branch_current(repo_root.to_path_buf(), 300);
    }

    Ok(outcome)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum AgentWorktreePolicy {
    Allow,
    #[default]
    Ask,
    Never,
}

impl AgentWorktreePolicy {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "allow" => Some(Self::Allow),
            "ask" => Some(Self::Ask),
            "never" => Some(Self::Never),
            _ => None,
        }
    }
}

fn agent_worktree_policy_path() -> Option<PathBuf> {
    crate::files::paths::misty_home_dir().map(|home| home.join("agent_worktree_policy.json"))
}

#[derive(Serialize, Deserialize)]
struct StoredPolicy {
    policy: AgentWorktreePolicy,
}

pub fn read_agent_worktree_policy() -> AgentWorktreePolicy {
    agent_worktree_policy_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|raw| serde_json::from_str::<StoredPolicy>(&raw).ok())
        .map(|s| s.policy)
        .unwrap_or(AgentWorktreePolicy::Ask)
}

pub fn write_agent_worktree_policy(policy: AgentWorktreePolicy) -> Result<(), String> {
    let Some(path) = agent_worktree_policy_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Couldn't prepare Misty home directory: {e}"))?;
    }
    let body = serde_json::to_vec_pretty(&StoredPolicy { policy })
        .map_err(|e| format!("Couldn't serialize worktree policy: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &body).map_err(|e| format!("Couldn't write worktree policy: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Couldn't save worktree policy: {e}"))?;
    Ok(())
}
