#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "Plugin manifests live in ~/.misty/plugins and ~/.config/herdr/plugins, and plugin state lives in the host's session folder"
)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use protocol::{HostError, PluginInfo};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[path = "plugins_manifest.rs"]
mod manifest_compat;
#[path = "plugins_wasm.rs"]
mod wasm;
#[path = "plugins_hooks.rs"]
pub(crate) mod hooks;
#[path = "plugins_sandbox.rs"]
mod sandbox;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct PluginCommandDecl {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum CommandEntry {
    Name(String),
    Detailed(PluginCommandDecl),
}

impl CommandEntry {
    fn label(&self) -> String {
        match self {
            Self::Name(s) => s.clone(),
            Self::Detailed(d) => d.name.clone(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct KeybindingDecl {
    pub key: String,
    pub command: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum KeybindingEntry {
    Raw(String),
    Detailed(KeybindingDecl),
}

impl KeybindingEntry {
    fn label(&self) -> String {
        match self {
            Self::Raw(s) => s.clone(),
            Self::Detailed(d) => format!("{} -> {}", d.key, d.command),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct PluginManifest {
    name: String,
    #[serde(default = "default_version")]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    entry: String,
    #[serde(default)]
    runtime: Option<String>,
    #[serde(default)]
    hooks: Vec<String>,
    #[serde(default)]
    commands: Vec<CommandEntry>,
    #[serde(default)]
    keybindings: Vec<KeybindingEntry>,
    #[serde(default)]
    permissions: Vec<String>,
    #[serde(default)]
    settings: HashMap<String, Value>,
    #[serde(default = "default_enabled")]
    enabled: bool,
}

fn default_version() -> String {
    "0.0.0".to_owned()
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone)]
struct LoadedPlugin {
    info: PluginInfo,
    dir: PathBuf,
    settings: HashMap<String, Value>,
}

struct PluginProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl PluginProcess {
    fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn send_notification(&mut self, method: &str, params: Value) -> Result<(), String> {
        let payload = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        });
        writeln!(self.stdin, "{payload}").map_err(|e| e.to_string())?;
        self.stdin.flush().map_err(|e| e.to_string())
    }

    fn call(&mut self, id: u64, method: &str, params: Value) -> Result<Value, String> {
        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        writeln!(self.stdin, "{payload}").map_err(|e| e.to_string())?;
        self.stdin.flush().map_err(|e| e.to_string())?;
        let mut line = String::new();
        let read = self
            .stdout
            .read_line(&mut line)
            .map_err(|e| format!("plugin read error: {e}"))?;
        if read == 0 {
            return Err("plugin closed stdout before replying".into());
        }
        let response: Value = serde_json::from_str(line.trim())
            .map_err(|e| format!("invalid JSON-RPC from plugin: {e}"))?;
        if let Some(error) = response.get("error").filter(|v| !v.is_null()) {
            let msg = error["message"]
                .as_str()
                .unwrap_or("plugin returned an error");
            return Err(msg.to_owned());
        }
        Ok(response.get("result").cloned().unwrap_or(Value::Null))
    }
}

impl Drop for PluginProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) struct Plugins {
    roots: Vec<(String, PathBuf)>,
    state_path: PathBuf,
    overrides: Mutex<HashMap<String, bool>>,
    processes: Mutex<HashMap<String, PluginProcess>>,
    next_id: AtomicU64,
}

impl Plugins {
    pub(crate) fn new(session_dir: &Path) -> Self {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        let mut roots = Vec::new();
        if let Some(home) = home {
            roots.push(("misty".to_owned(), home.join(".misty").join("plugins")));
            roots.push((
                "herdr".to_owned(),
                home.join(".config").join("herdr").join("plugins"),
            ));
        }
        Self::with_roots(roots, session_dir.join("plugins_state.json"))
    }

    pub(crate) fn with_roots(roots: Vec<(String, PathBuf)>, state_path: PathBuf) -> Self {
        let overrides = load_overrides(&state_path);
        Self {
            roots,
            state_path,
            overrides: Mutex::new(overrides),
            processes: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    fn misty_root(&self) -> Result<PathBuf, HostError> {
        self.roots
            .iter()
            .find(|(source, _)| source == "misty")
            .or_else(|| self.roots.first())
            .map(|(_, path)| path.clone())
            .ok_or_else(|| HostError::Failed("no plugins directory configured".into()))
    }

    fn scan_loaded(&self) -> Vec<LoadedPlugin> {
        let overrides = self
            .overrides
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let running_names: HashMap<String, bool> = {
            let mut procs = self
                .processes
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            procs.retain(|_, proc| proc.alive());
            procs.keys().map(|k| (k.clone(), true)).collect()
        };
        let mut by_name: HashMap<String, LoadedPlugin> = HashMap::new();
        for (source, root) in &self.roots {
            let Ok(entries) = std::fs::read_dir(root) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(file_type) = entry.file_type() else {
                    continue;
                };
                if file_type.is_symlink() || !file_type.is_dir() {
                    continue;
                }
                let dir = entry.path();
                let Some((manifest_path, manifest)) = manifest_compat::read_manifest_in_dir(&dir)
                else {
                    continue;
                };
                let name = manifest.name.trim().to_owned();
                if name.is_empty() || by_name.contains_key(&name) {
                    continue;
                }
                let enabled = overrides.get(&name).copied().unwrap_or(manifest.enabled);
                let running = running_names.contains_key(&name);
                let info = PluginInfo {
                    name: name.clone(),
                    version: manifest.version,
                    description: manifest.description,
                    entry: manifest.entry,
                    permissions: manifest.permissions,
                    enabled,
                    path: manifest_path,
                    source: source.clone(),
                    runtime: manifest.runtime,
                    hooks: manifest.hooks,
                    commands: manifest.commands.iter().map(CommandEntry::label).collect(),
                    keybindings: manifest
                        .keybindings
                        .iter()
                        .map(KeybindingEntry::label)
                        .collect(),
                    running,
                };
                by_name.insert(
                    name,
                    LoadedPlugin {
                        info,
                        dir,
                        settings: manifest.settings,
                    },
                );
            }
        }
        let mut list: Vec<LoadedPlugin> = by_name.into_values().collect();
        list.sort_by(|a, b| a.info.name.cmp(&b.info.name));
        list
    }

    pub(crate) fn list(&self) -> Vec<PluginInfo> {
        self.scan_loaded().into_iter().map(|p| p.info).collect()
    }

    pub(crate) fn toggle(&self, name: &str, enabled: bool) -> Result<Vec<PluginInfo>, HostError> {
        let exists = self.list().iter().any(|plugin| plugin.name == name);
        if !exists {
            return Err(HostError::NotFound(format!("plugin {name}")));
        }
        {
            let mut overrides = self
                .overrides
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            overrides.insert(name.to_owned(), enabled);
            if let Err(error) =
                crate::herdr::persist::io::save_json_to_path(&self.state_path, &*overrides)
            {
                return Err(HostError::Failed(format!(
                    "couldn't save plugin state: {error}"
                )));
            }
        }
        if !enabled {
            self.stop_plugin(name);
        }
        Ok(self.list())
    }

    pub(crate) fn install(
        &self,
        source: &str,
        name_override: Option<&str>,
    ) -> Result<Vec<PluginInfo>, HostError> {
        let source = source.trim();
        if source.is_empty() {
            return Err(HostError::Denied("say which plugin folder or URL to install".into()));
        }
        let root = self.misty_root()?;
        std::fs::create_dir_all(&root)
            .map_err(|e| HostError::Failed(format!("couldn't create plugins folder: {e}")))?;

        let stage = tempfile::tempdir_in(&root)
            .map_err(|e| HostError::Failed(format!("couldn't prepare plugin staging dir: {e}")))?;
        let stage_dir = stage.path().join("plugin");

        if is_git_source(source) {
            let output = Command::new("git")
                .args(["clone", "--depth", "1", "--", source])
                .arg(&stage_dir)
                .stdin(Stdio::null())
                .output()
                .map_err(|e| HostError::Failed(format!("couldn't run git clone: {e}")))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                return Err(HostError::Failed(format!(
                    "git clone failed: {}",
                    if stderr.is_empty() { "unknown error" } else { &stderr }
                )));
            }
            let _ = std::fs::remove_dir_all(stage_dir.join(".git"));
        } else if source.starts_with("http://") || source.starts_with("https://") {
            return Err(HostError::Denied(
                "HTTP plugin URLs must be a Git repository URL (ending in .git or github.com/gitlab.com) or installed from the catalog".into(),
            ));
        } else {
            let local_path = PathBuf::from(source);
            if !local_path.is_dir() {
                return Err(HostError::NotFound(format!(
                    "plugin folder {} does not exist",
                    local_path.display()
                )));
            }
            copy_dir_recursive(&local_path, &stage_dir)
                .map_err(|e| HostError::Failed(format!("couldn't copy plugin folder: {e}")))?;
        }

        let Some((_, manifest)) = read_manifest_in_dir(&stage_dir) else {
            return Err(HostError::Denied(
                "installed folder has no valid plugin.json or plugin.toml manifest".into(),
            ));
        };
        let target_name = name_override
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(manifest.name.trim());
        validate_plugin_name(target_name)?;
        let dest = root.join(target_name);
        if dest.exists() {
            self.stop_plugin(target_name);
            std::fs::remove_dir_all(&dest)
                .map_err(|e| HostError::Failed(format!("couldn't replace existing plugin: {e}")))?;
        }
        std::fs::rename(&stage_dir, &dest)
            .map_err(|e| HostError::Failed(format!("couldn't install plugin: {e}")))?;
        Ok(self.list())
    }

    pub(crate) fn uninstall(&self, name: &str) -> Result<Vec<PluginInfo>, HostError> {
        validate_plugin_name(name)?;
        let loaded = self
            .scan_loaded()
            .into_iter()
            .find(|p| p.info.name == name)
            .ok_or_else(|| HostError::NotFound(format!("plugin {name}")))?;
        let misty_root = self.misty_root()?;
        if !loaded.dir.starts_with(&misty_root) {
            return Err(HostError::Denied(format!(
                "plugin {name} lives outside Misty's plugins folder ({}); disable it instead",
                loaded.dir.display()
            )));
        }
        self.stop_plugin(name);
        std::fs::remove_dir_all(&loaded.dir)
            .map_err(|e| HostError::Failed(format!("couldn't remove plugin {name}: {e}")))?;
        {
            let mut overrides = self
                .overrides
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            overrides.remove(name);
            let _ = crate::herdr::persist::io::save_json_to_path(&self.state_path, &*overrides);
        }
        Ok(self.list())
    }

    pub(crate) fn invoke(
        &self,
        name: &str,
        method: &str,
        params_json: &str,
    ) -> Result<String, HostError> {
        let loaded = self
            .scan_loaded()
            .into_iter()
            .find(|p| p.info.name == name)
            .ok_or_else(|| HostError::NotFound(format!("plugin {name}")))?;
        if !loaded.info.enabled {
            return Err(HostError::Denied(format!("plugin {name} is disabled")));
        }
        enforce_method_permission(&loaded.info.permissions, method)?;
        let params: Value = if params_json.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(params_json)
                .map_err(|e| HostError::Denied(format!("plugin params aren't valid JSON: {e}")))?
        };
        if loaded.info.runtime.as_deref() == Some("wasm")
            || loaded.info.entry.to_ascii_lowercase().ends_with(".wasm")
        {
            let entry = resolve_entry_path(&loaded.dir, &loaded.info.entry)?;
            let bytes = std::fs::read(&entry)
                .map_err(|e| HostError::Failed(format!("couldn't read wasm module: {e}")))?;
            let result = wasm::WasmWorkerRuntime::global()
                .call_json_rpc(
                    &bytes,
                    method,
                    &params,
                    &loaded.info.permissions,
                    wasm::HOOK_TIMEOUT,
                )
                .map_err(|e| HostError::Failed(e.to_string()))?;
            return Ok(result.to_string());
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut procs = self
            .processes
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let proc = ensure_process(&mut procs, &loaded)?;
        let result = proc.call(id, method, params).map_err(HostError::Failed)?;
        Ok(result.to_string())
    }

    pub(crate) fn dispatch_hook(&self, hook: &str, data: Value) {
        let targets: Vec<LoadedPlugin> = self
            .scan_loaded()
            .into_iter()
            .filter(|p| {
                p.info.enabled
                    && !p.info.entry.trim().is_empty()
                    && p.info.hooks.iter().any(|h| h == hook || h == "*")
                    && has_hook_permission(&p.info.permissions, hook)
            })
            .collect();
        if targets.is_empty() {
            return;
        }
        let mut procs = self
            .processes
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for plugin in targets {
            match ensure_process(&mut procs, &plugin) {
                Ok(proc) => {
                    if let Err(error) = proc.send_notification(
                        "hook",
                        json!({
                            "event": hook,
                            "data": data,
                        }),
                    ) {
                        tracing::warn!(plugin = %plugin.info.name, %hook, %error, "plugin hook dispatch failed");
                        procs.remove(&plugin.info.name);
                    }
                }
                Err(error) => {
                    tracing::warn!(plugin = %plugin.info.name, %hook, %error, "couldn't start plugin for hook");
                }
            }
        }
    }

    pub(crate) fn stop_plugin(&self, name: &str) {
        if let Some(mut proc) = self
            .processes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(name)
        {
            proc.stop();
        }
    }

    pub(crate) fn stop_all(&self) {
        let mut procs = self
            .processes
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for (_, mut proc) in procs.drain() {
            proc.stop();
        }
    }
}

impl Drop for Plugins {
    fn drop(&mut self) {
        self.stop_all();
    }
}

fn validate_plugin_name(name: &str) -> Result<(), HostError> {
    if name.is_empty()
        || name.len() > 64
        || name == "."
        || name == ".."
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(HostError::Denied(format!(
            "invalid plugin name {name:?}: use 1-64 ASCII letters, digits, '.', '_' or '-'"
        )));
    }
    Ok(())
}

fn is_git_source(source: &str) -> bool {
    source.ends_with(".git")
        || source.starts_with("git@")
        || source.starts_with("ssh://")
        || source.starts_with("https://github.com/")
        || source.starts_with("https://gitlab.com/")
        || source.starts_with("https://codeberg.org/")
}

fn read_manifest_in_dir(dir: &Path) -> Option<(PathBuf, PluginManifest)> {
    manifest_compat::read_manifest_in_dir(dir)
}

fn resolve_entry_path(dir: &Path, entry: &str) -> Result<PathBuf, HostError> {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return Err(HostError::Denied("plugin has no entry script configured".into()));
    }
    let rel = Path::new(trimmed);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
    {
        return Err(HostError::Denied(
            "plugin entry must be a relative path inside the plugin folder".into(),
        ));
    }
    let full = dir.join(rel);
    if !full.is_file() {
        return Err(HostError::NotFound(format!(
            "plugin entry {} not found",
            full.display()
        )));
    }
    Ok(full)
}

fn has_hook_permission(permissions: &[String], hook: &str) -> bool {
    permissions.iter().any(|p| {
        p == "*"
            || p == "events:subscribe"
            || p == "hooks:*"
            || p == hook
            || p == &format!("hook:{hook}")
            || (hook.starts_with("terminal.") && (p == "terminal:read" || p == "terminal:*"))
    })
}

fn enforce_method_permission(permissions: &[String], method: &str) -> Result<(), HostError> {
    let required: Option<&str> = if method.starts_with("terminal.write")
        || method.starts_with("terminal.prompt")
        || method.starts_with("terminal.spawn")
        || method.starts_with("terminal.close")
    {
        Some("terminal:write")
    } else if method.starts_with("terminal.") {
        Some("terminal:read")
    } else if method.starts_with("events.") {
        Some("events:subscribe")
    } else if method.starts_with("fs.") {
        Some("fs:read")
    } else if method.starts_with("network.") {
        Some("network")
    } else {
        None
    };
    let Some(needed) = required else {
        return Ok(());
    };
    let granted = permissions
        .iter()
        .any(|p| p == "*" || p == needed || (needed.starts_with("terminal:") && p == "terminal:*"));
    if granted {
        Ok(())
    } else {
        Err(HostError::Denied(format!(
            "plugin does not declare required permission {needed:?} for {method}"
        )))
    }
}

fn spawn_plugin_process(loaded: &LoadedPlugin) -> Result<PluginProcess, HostError> {
    let entry = resolve_entry_path(&loaded.dir, &loaded.info.entry)?;
    let runtime = loaded
        .info
        .runtime
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| match entry.extension().and_then(|e| e.to_str()) {
            Some("js" | "mjs" | "cjs") => "node".to_owned(),
            Some("py") => "python3".to_owned(),
            Some("sh") => "sh".to_owned(),
            _ => "binary".to_owned(),
        });

    let mut cmd = match runtime.as_str() {
        "node" | "nodejs" => {
            let mut c = Command::new("node");
            c.arg(&entry);
            c
        }
        "bun" => {
            let mut c = Command::new("bun");
            c.arg("run").arg(&entry);
            c
        }
        "deno" => {
            let mut c = Command::new("deno");
            c.arg("run").arg(&entry);
            c
        }
        "python" | "python3" => {
            let mut c = Command::new("python3");
            c.arg("-u").arg(&entry);
            c
        }
        "sh" | "bash" => {
            let mut c = Command::new("sh");
            c.arg(&entry);
            c
        }
        "binary" | "exec" | "native" | "herdr-native" => Command::new(&entry),
        other => {
            return Err(HostError::Denied(format!(
                "unsupported plugin runtime {other:?}"
            )));
        }
    };

    cmd.current_dir(&loaded.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env_clear();

    // Pass only minimal safe environment variables to isolated plugin subprocess.
    for key in ["PATH", "HOME", "LANG", "TMPDIR", "USER", "TERM"] {
        if let Ok(val) = std::env::var(key) {
            cmd.env(key, val);
        }
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd.env("MISTY_PLUGIN_NAME", &loaded.info.name);
    cmd.env("MISTY_PLUGIN_VERSION", &loaded.info.version);
    cmd.env("MISTY_PLUGIN_DIR", &loaded.dir);
    cmd.env(
        "MISTY_PLUGIN_PERMISSIONS",
        loaded.info.permissions.join(","),
    );
    if let Ok(settings_json) = serde_json::to_string(&loaded.settings) {
        cmd.env("MISTY_PLUGIN_SETTINGS", settings_json);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| HostError::Failed(format!("couldn't start plugin {}: {e}", loaded.info.name)))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| HostError::Failed("plugin has no stdin pipe".into()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| HostError::Failed("plugin has no stdout pipe".into()))?;
    Ok(PluginProcess {
        child,
        stdin,
        stdout: BufReader::new(stdout),
    })
}

fn ensure_process<'a>(
    procs: &'a mut HashMap<String, PluginProcess>,
    loaded: &LoadedPlugin,
) -> Result<&'a mut PluginProcess, HostError> {
    let needs_spawn = procs
        .get_mut(&loaded.info.name)
        .is_none_or(|proc| !proc.alive());
    if needs_spawn {
        procs.remove(&loaded.info.name);
        if procs.len() >= sandbox::MAX_CONCURRENT_WORKERS {
            return Err(HostError::Denied(format!(
                "maximum concurrent plugin workers ({}) reached",
                sandbox::MAX_CONCURRENT_WORKERS
            )));
        }
        let started = spawn_plugin_process(loaded)?;
        procs.insert(loaded.info.name.clone(), started);
    }
    procs
        .get_mut(&loaded.info.name)
        .ok_or_else(|| HostError::Failed("plugin process unavailable".into()))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            if entry.file_name() == ".git" {
                continue;
            }
            copy_dir_recursive(&from, &to)?;
        } else if ty.is_file() {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

fn load_overrides(path: &Path) -> HashMap<String, bool> {
    let Ok(bytes) = std::fs::read(path) else {
        return HashMap::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_manifest(root: &Path, folder: &str, body: &str) {
        let dir = root.join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("plugin.json"), body).unwrap();
    }

    #[test]
    fn scans_misty_and_herdr_roots_deduplicates_and_persists_toggles() {
        let temp = tempfile::tempdir().unwrap();
        let misty_root = temp.path().join("misty-plugins");
        let herdr_root = temp.path().join("herdr-plugins");
        let state_path = temp.path().join("plugins_state.json");

        write_manifest(
            &misty_root,
            "alpha",
            r#"{
                "name": "alpha",
                "version": "1.2.0",
                "description": "Misty alpha plugin",
                "entry": "index.js",
                "runtime": "node",
                "hooks": ["terminal.state"],
                "commands": ["alpha.run"],
                "keybindings": [{"key": "Ctrl+b a", "command": "alpha.run"}],
                "permissions": ["terminal:read", "terminal:write"],
                "enabled": true
            }"#,
        );
        write_manifest(
            &herdr_root,
            "alpha-dup",
            r#"{
                "name": "alpha",
                "version": "0.1.0",
                "description": "Shadowed by misty root",
                "entry": "old.js"
            }"#,
        );
        // Also verify plugin.toml parsing!
        let beta_dir = herdr_root.join("beta");
        std::fs::create_dir_all(&beta_dir).unwrap();
        std::fs::write(
            beta_dir.join("plugin.toml"),
            r#"
name = "beta"
version = "0.5.0"
description = "TOML manifest plugin"
entry = "main.sh"
runtime = "sh"
hooks = ["terminal.closed"]
permissions = ["events:subscribe"]
enabled = false
"#,
        )
        .unwrap();
        write_manifest(&herdr_root, "broken", "{not-json");

        let loader = Plugins::with_roots(
            vec![
                ("misty".into(), misty_root.clone()),
                ("herdr".into(), herdr_root.clone()),
            ],
            state_path.clone(),
        );

        let list = loader.list();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "alpha");
        assert_eq!(list[0].version, "1.2.0");
        assert_eq!(list[0].source, "misty");
        assert_eq!(list[0].runtime.as_deref(), Some("node"));
        assert_eq!(list[0].hooks, vec!["terminal.state"]);
        assert_eq!(list[0].commands, vec!["alpha.run"]);
        assert_eq!(list[0].keybindings, vec!["Ctrl+b a -> alpha.run"]);
        assert!(list[0].enabled);
        assert_eq!(list[0].permissions, vec!["terminal:read", "terminal:write"]);

        assert_eq!(list[1].name, "beta");
        assert_eq!(list[1].source, "herdr");
        assert!(!list[1].enabled);

        let updated = loader.toggle("beta", true).unwrap();
        assert!(updated.iter().find(|p| p.name == "beta").unwrap().enabled);

        assert!(loader.toggle("missing", true).is_err());

        let reloaded = Plugins::with_roots(
            vec![("misty".into(), misty_root), ("herdr".into(), herdr_root)],
            state_path,
        );
        assert!(reloaded
            .list()
            .iter()
            .find(|p| p.name == "beta")
            .unwrap()
            .enabled);
    }

    #[cfg(unix)]
    #[test]
    fn executes_plugin_over_json_rpc_enforces_permissions_and_installs_uninstalls() {
        let temp = tempfile::tempdir().unwrap();
        let misty_root = temp.path().join("misty-plugins");
        let source_dir = temp.path().join("src-echo");
        let state_path = temp.path().join("plugins_state.json");

        std::fs::create_dir_all(&source_dir).unwrap();
        std::fs::write(
            source_dir.join("plugin.json"),
            r#"{
                "name": "echo-plugin",
                "version": "1.0.0",
                "description": "Echo JSON-RPC test plugin",
                "entry": "run.sh",
                "runtime": "sh",
                "hooks": ["terminal.state"],
                "permissions": ["terminal:read", "events:subscribe"],
                "enabled": true
            }"#,
        )
        .unwrap();
        std::fs::write(
            source_dir.join("run.sh"),
            r#"#!/bin/sh
while IFS= read -r line; do
  echo '{"jsonrpc":"2.0","id":1,"result":{"ok":true,"plugin":"'"$MISTY_PLUGIN_NAME"'"}}'
done
"#,
        )
        .unwrap();

        let plugins = Plugins::with_roots(vec![("misty".into(), misty_root)], state_path);
        let installed = plugins
            .install(source_dir.to_str().unwrap(), None)
            .unwrap();
        assert_eq!(installed.len(), 1);
        assert_eq!(installed[0].name, "echo-plugin");

        // Permitted RPC succeeds.
        let reply = plugins
            .invoke("echo-plugin", "terminal.inspect", r#"{"id":"t1"}"#)
            .unwrap();
        let parsed: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["plugin"], "echo-plugin");

        // Unpermitted RPC is rejected before reaching the plugin.
        let denied = plugins.invoke("echo-plugin", "terminal.write", r#"{"id":"t1"}"#);
        assert!(matches!(denied, Err(HostError::Denied(_))));

        // Hook dispatch works cleanly.
        plugins.dispatch_hook("terminal.state", json!({ "id": "t1", "state": "working" }));

        // Uninstall stops subprocess and deletes folder.
        let after = plugins.uninstall("echo-plugin").unwrap();
        assert!(after.is_empty());
    }
}
