//! Managed background commands for a chat thread:
//! launch, restart, stop, delete, monitor, live output tail, and notify on output or exit.

#![allow(
    clippy::disallowed_methods,
    reason = "persists managed command registry under ~/.misty and checks linked working directories"
)]

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter};

use super::BackgroundCommandItem;
use misty_core::clock::now_ms;

const MAX_OUTPUT_BYTES: usize = 64 * 1024;
const MAX_PERSISTED_OUTPUT_BYTES: usize = 16 * 1024;
const MAX_PERSISTED_COMMANDS: usize = 200;
const MAX_PERSISTED_FILE_BYTES: u64 = 4 * 1024 * 1024;

fn scope_key(account: &str, conversation_id: &str, id: &str) -> String {
    format!("{account}\n{conversation_id}\n{id}")
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ManagedCommandMeta {
    pub id: String,
    #[serde(default)]
    pub account: String,
    pub conversation_id: String,
    pub label: String,
    pub command: String,
    pub cwd: String,
    pub kind: String,
    pub status: String,
    pub pid: Option<u32>,
    pub output_tail: String,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    pub notify_on_output: bool,
    pub notify_on_exit: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedRegistry {
    #[serde(default)]
    commands: Vec<ManagedCommandMeta>,
    #[serde(default)]
    dismissed: Vec<String>,
    #[serde(default)]
    notify_prefs: HashMap<String, (bool, bool)>,
}

struct RunningHandle {
    pid: u32,
    reaped: Arc<AtomicBool>,
}

#[derive(Default)]
struct Registry {
    commands: HashMap<String, Arc<Mutex<ManagedCommandMeta>>>,
    running: HashMap<String, RunningHandle>,
    dismissed: HashSet<String>,
    notify_prefs: HashMap<String, (bool, bool)>,
}

fn state_file_path() -> Option<PathBuf> {
    misty_core::files::paths::misty_home_dir().map(|dir| dir.join("managed_commands.json"))
}

fn trim_tail_to(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut cut = text.len() - max_bytes;
    while cut < text.len() && !text.is_char_boundary(cut) {
        cut += 1;
    }
    text[cut..].to_owned()
}

fn load_registry() -> Mutex<Registry> {
    let mut reg = Registry::default();
    if let Some(path) = state_file_path() {
        let ok_file = std::fs::symlink_metadata(&path).ok().is_some_and(|m| {
            !m.file_type().is_symlink() && m.is_file() && m.len() <= MAX_PERSISTED_FILE_BYTES
        });
        if ok_file {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(persisted) = serde_json::from_str::<PersistedRegistry>(&raw) {
                    let now = now_ms();
                    for mut meta in persisted.commands.into_iter().take(MAX_PERSISTED_COMMANDS) {
                        if meta.status == "running" {
                            meta.status = "stopped".to_owned();
                            meta.pid = None;
                            if meta.ended_at_ms.is_none() {
                                meta.ended_at_ms = Some(now);
                            }
                        }
                        let id = meta.id.clone();
                        reg.commands.insert(id, Arc::new(Mutex::new(meta)));
                    }
                    for key in persisted.dismissed {
                        reg.dismissed.insert(key);
                    }
                    reg.notify_prefs = persisted.notify_prefs;
                }
            }
        }
    }
    Mutex::new(reg)
}

fn persist_locked(reg: &Registry) {
    let Some(path) = state_file_path() else {
        return;
    };
    let mut commands: Vec<ManagedCommandMeta> = reg
        .commands
        .values()
        .map(|entry| {
            let mut meta = entry.lock().unwrap_or_else(|e| e.into_inner()).clone();
            meta.output_tail = trim_tail_to(&meta.output_tail, MAX_PERSISTED_OUTPUT_BYTES);
            meta
        })
        .collect();
    commands.sort_by_key(|m| std::cmp::Reverse(m.started_at_ms));
    commands.truncate(MAX_PERSISTED_COMMANDS);

    let snapshot = PersistedRegistry {
        commands,
        dismissed: reg.dismissed.iter().cloned().collect(),
        notify_prefs: reg.notify_prefs.clone(),
    };
    let Ok(bytes) = serde_json::to_vec_pretty(&snapshot) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() {
            return;
        }
    }
    let tmp = path.with_extension(format!("json.{}.tmp", uuid::Uuid::new_v4().simple()));
    if std::fs::write(&tmp, &bytes).is_err() {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(load_registry);

fn append_tail(buf: &mut String, line: &str) {
    buf.push_str(line);
    if buf.len() > MAX_OUTPUT_BYTES {
        let mut cut = buf.len() - MAX_OUTPUT_BYTES;
        while cut < buf.len() && !buf.is_char_boundary(cut) {
            cut += 1;
        }
        buf.drain(..cut);
    }
}

fn terminate_handle(handle: RunningHandle) {
    let pid = handle.pid;
    if pid == 0 {
        return;
    }
    #[cfg(unix)]
    {
        if let Ok(pgid) = libc::pid_t::try_from(pid) {
            // SAFETY: kill with negated pgid signals the child's process group created via process_group(0).
            unsafe {
                libc::kill(-pgid, libc::SIGTERM);
            }
            let reaped = handle.reaped;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                if !reaped.load(Ordering::SeqCst) {
                    // SAFETY: child has not been reaped yet so its process group ID is still valid.
                    unsafe {
                        libc::kill(-pgid, libc::SIGKILL);
                    }
                }
            });
        }
    }
    #[cfg(windows)]
    {
        let _ = handle.reaped;
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let _ = cmd.status();
    }
}

fn ensure_owner(
    meta: &ManagedCommandMeta,
    account: &str,
    conversation_id: &str,
) -> Result<(), String> {
    if meta.account != account || meta.conversation_id != conversation_id {
        return Err("That command belongs to another chat or account.".into());
    }
    Ok(())
}

pub(super) fn list_for_conversation(
    account: &str,
    conversation_id: &str,
) -> Vec<BackgroundCommandItem> {
    let reg = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    for entry in reg.commands.values() {
        let meta = entry.lock().unwrap_or_else(|e| e.into_inner());
        if meta.account != account
            || meta.conversation_id != conversation_id
            || reg
                .dismissed
                .contains(&scope_key(account, conversation_id, &meta.id))
        {
            continue;
        }
        out.push(to_item(&meta));
    }
    out.sort_by_key(|item| std::cmp::Reverse(item.started_at_ms));
    out
}

pub(super) fn is_dismissed(account: &str, conversation_id: &str, id: &str) -> bool {
    let reg = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    reg.dismissed
        .contains(&scope_key(account, conversation_id, id))
}

pub(super) fn notify_prefs_for(account: &str, conversation_id: &str, id: &str) -> (bool, bool) {
    REGISTRY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .notify_prefs
        .get(&scope_key(account, conversation_id, id))
        .copied()
        .unwrap_or((false, false))
}

fn to_item(meta: &ManagedCommandMeta) -> BackgroundCommandItem {
    BackgroundCommandItem {
        id: meta.id.clone(),
        tool_use_id: None,
        kind: meta.kind.clone(),
        label: meta.label.clone(),
        command: Some(meta.command.clone()),
        cwd: Some(meta.cwd.clone()),
        pid: meta.pid,
        status: meta.status.clone(),
        output_tail: meta.output_tail.clone(),
        started_at_ms: meta.started_at_ms,
        ended_at_ms: meta.ended_at_ms,
        stoppable: meta.status == "running",
        managed: true,
        notify_on_output: meta.notify_on_output,
        notify_on_exit: meta.notify_on_exit,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn start_managed(
    app: AppHandle,
    account: String,
    conversation_id: String,
    folder: String,
    command: String,
    label: Option<String>,
    monitor: bool,
    notify_on_output: bool,
    notify_on_exit: bool,
    reuse_id: Option<String>,
) -> Result<BackgroundCommandItem, String> {
    let trimmed_cmd = command.trim();
    if trimmed_cmd.is_empty() {
        return Err("Command cannot be empty.".into());
    }
    let cwd = Path::new(folder.trim());
    if !cwd.is_dir() {
        return Err("Choose a valid working folder before starting a command.".into());
    }
    let id = reuse_id.unwrap_or_else(|| format!("mcmd_{}", uuid::Uuid::new_v4().simple()));
    let title = label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(trimmed_cmd)
        .chars()
        .take(120)
        .collect::<String>();

    let shell_cfg = misty_core::project::shell_config::read_shell_config();
    #[cfg(windows)]
    let mut proc_cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", trimmed_cmd]);
        c
    };
    #[cfg(not(windows))]
    let mut proc_cmd = {
        let shell = shell_cfg
            .program
            .as_deref()
            .filter(|p| Path::new(p).is_file())
            .unwrap_or("/bin/sh");
        let mut c = Command::new(shell);
        c.args(["-c", trimmed_cmd]);
        c.env("PATH", misty_core::project::search_path::search_path());
        c
    };
    for (k, v) in &shell_cfg.env {
        if !k.is_empty() && k != "TERM_PROGRAM" {
            proc_cmd.env(k, v);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        proc_cmd.process_group(0);
    }
    let mut child = proc_cmd
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn't start command: {e}"))?;

    let pid = child.id();
    let reaped = Arc::new(AtomicBool::new(false));
    let meta = Arc::new(Mutex::new(ManagedCommandMeta {
        id: id.clone(),
        account: account.clone(),
        conversation_id: conversation_id.clone(),
        label: title.clone(),
        command: trimmed_cmd.to_owned(),
        cwd: cwd.to_string_lossy().into_owned(),
        kind: if monitor { "monitor" } else { "command" }.to_owned(),
        status: "running".to_owned(),
        pid: Some(pid),
        output_tail: String::new(),
        started_at_ms: now_ms(),
        ended_at_ms: None,
        notify_on_output,
        notify_on_exit,
    }));

    {
        let mut reg = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(old_handle) = reg.running.insert(
            id.clone(),
            RunningHandle {
                pid,
                reaped: Arc::clone(&reaped),
            },
        ) {
            terminate_handle(old_handle);
        }
        let key = scope_key(&account, &conversation_id, &id);
        reg.dismissed.remove(&key);
        reg.notify_prefs
            .insert(key, (notify_on_output, notify_on_exit));
        reg.commands.insert(id.clone(), meta.clone());
        persist_locked(&reg);
    }

    let spawn_pipe = |reader: Box<dyn std::io::Read + Send>,
                      meta: Arc<Mutex<ManagedCommandMeta>>,
                      app: AppHandle| {
        std::thread::spawn(move || {
            let mut br = BufReader::new(reader);
            let mut line = String::new();
            let mut last_notify_ms = 0i64;
            loop {
                line.clear();
                match br.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let (should_notify, conv, cid, lbl) = {
                            let mut guard = meta.lock().unwrap_or_else(|e| e.into_inner());
                            append_tail(&mut guard.output_tail, &line);
                            (
                                guard.notify_on_output,
                                guard.conversation_id.clone(),
                                guard.id.clone(),
                                guard.label.clone(),
                            )
                        };
                        let now = now_ms();
                        if should_notify && now - last_notify_ms >= 3000 {
                            last_notify_ms = now;
                            let _ = app.emit(
                                "misty:managed-command-event",
                                json!({
                                    "kind": "output",
                                    "conversationId": conv,
                                    "id": cid,
                                    "label": lbl,
                                    "preview": line.trim(),
                                }),
                            );
                        }
                    }
                }
            }
        })
    };

    let h_out = child
        .stdout
        .take()
        .map(|s| spawn_pipe(Box::new(s), meta.clone(), app.clone()));
    let h_err = child
        .stderr
        .take()
        .map(|s| spawn_pipe(Box::new(s), meta.clone(), app.clone()));

    let wait_meta = meta.clone();
    let wait_id = id.clone();
    std::thread::spawn(move || {
        let status = child.wait().ok();
        reaped.store(true, Ordering::SeqCst);
        if let Some(h) = h_out {
            let _ = h.join();
        }
        if let Some(h) = h_err {
            let _ = h.join();
        }
        let (notify_exit, conv, lbl, final_status) = {
            let mut guard = wait_meta.lock().unwrap_or_else(|e| e.into_inner());
            if guard.status == "running" {
                guard.status = match status {
                    Some(st) if st.success() => "completed".to_owned(),
                    _ => "failed".to_owned(),
                };
            }
            guard.pid = None;
            guard.ended_at_ms = Some(now_ms());
            (
                guard.notify_on_exit,
                guard.conversation_id.clone(),
                guard.label.clone(),
                guard.status.clone(),
            )
        };
        if let Ok(mut reg) = REGISTRY.lock() {
            if reg
                .running
                .get(&wait_id)
                .is_some_and(|h| Arc::ptr_eq(&h.reaped, &reaped))
            {
                reg.running.remove(&wait_id);
            }
            persist_locked(&reg);
        }
        if notify_exit {
            let _ = app.emit(
                "misty:managed-command-event",
                json!({
                    "kind": "exit",
                    "conversationId": conv,
                    "id": wait_id,
                    "label": lbl,
                    "status": final_status,
                }),
            );
        }
    });

    let guard = meta.lock().unwrap_or_else(|e| e.into_inner());
    Ok(to_item(&guard))
}

pub(super) fn stop_managed(account: &str, conversation_id: &str, id: &str) -> Result<bool, String> {
    let mut reg = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(meta) = reg.commands.get(id).cloned() else {
        return Ok(false);
    };
    {
        let guard = meta.lock().unwrap_or_else(|e| e.into_inner());
        ensure_owner(&guard, account, conversation_id)?;
    }
    if let Some(handle) = reg.running.remove(id) {
        terminate_handle(handle);
    }
    {
        let mut guard = meta.lock().unwrap_or_else(|e| e.into_inner());
        guard.status = "stopped".to_owned();
        guard.pid = None;
        guard.ended_at_ms = Some(now_ms());
    }
    persist_locked(&reg);
    Ok(true)
}

pub(super) fn stop_all_for_conversation(account: &str, conversation_id: &str) -> usize {
    let mut reg = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let matching_ids: Vec<String> = reg
        .commands
        .iter()
        .filter_map(|(id, entry)| {
            let guard = entry.lock().unwrap_or_else(|e| e.into_inner());
            (guard.account == account
                && guard.conversation_id == conversation_id
                && guard.status == "running")
                .then(|| id.clone())
        })
        .collect();
    let mut stopped = 0usize;
    let now = now_ms();
    for id in matching_ids {
        if let Some(handle) = reg.running.remove(&id) {
            terminate_handle(handle);
        }
        if let Some(entry) = reg.commands.get(&id) {
            let mut guard = entry.lock().unwrap_or_else(|e| e.into_inner());
            if guard.status == "running" {
                guard.status = "stopped".to_owned();
                guard.pid = None;
                guard.ended_at_ms = Some(now);
                stopped += 1;
            }
        }
    }
    if stopped > 0 {
        persist_locked(&reg);
    }
    stopped
}

pub(super) fn delete_command(account: &str, conversation_id: &str, id: &str) -> Result<(), String> {
    let mut reg = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(meta) = reg.commands.get(id).cloned() {
        {
            let guard = meta.lock().unwrap_or_else(|e| e.into_inner());
            ensure_owner(&guard, account, conversation_id)?;
        }
        if let Some(handle) = reg.running.remove(id) {
            terminate_handle(handle);
        }
        reg.commands.remove(id);
    }
    let key = scope_key(account, conversation_id, id);
    reg.dismissed.insert(key.clone());
    reg.notify_prefs.remove(&key);
    persist_locked(&reg);
    Ok(())
}

pub(super) fn update_notify(
    account: &str,
    conversation_id: &str,
    id: &str,
    notify_on_output: Option<bool>,
    notify_on_exit: Option<bool>,
) -> Result<(), String> {
    let mut reg = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(meta) = reg.commands.get(id) {
        let guard = meta.lock().unwrap_or_else(|e| e.into_inner());
        ensure_owner(&guard, account, conversation_id)?;
    }
    let key = scope_key(account, conversation_id, id);
    let cur = reg
        .notify_prefs
        .get(&key)
        .copied()
        .unwrap_or((false, false));
    let next = (
        notify_on_output.unwrap_or(cur.0),
        notify_on_exit.unwrap_or(cur.1),
    );
    reg.notify_prefs.insert(key, next);
    if let Some(meta) = reg.commands.get(id) {
        let mut guard = meta.lock().unwrap_or_else(|e| e.into_inner());
        guard.notify_on_output = next.0;
        guard.notify_on_exit = next.1;
    }
    persist_locked(&reg);
    Ok(())
}

pub(super) fn get_managed_meta(
    account: &str,
    conversation_id: &str,
    id: &str,
) -> Result<Option<ManagedCommandMeta>, String> {
    let reg = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(entry) = reg.commands.get(id) else {
        return Ok(None);
    };
    let guard = entry.lock().unwrap_or_else(|e| e.into_inner());
    ensure_owner(&guard, account, conversation_id)?;
    Ok(Some(guard.clone()))
}
