//! Host status and per-process CPU/memory breakdown for Misty's agents, shells, and VMs.
//! Never exposes raw secret arguments or URL credentials.
use super::{linked_path, person_window, tracked, ModeOwner};
use misty_core::protocol::{ClientMessage, Reply};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostResources {
    cpu_percent: f32,
    cpu_count: usize,
    memory_used: u64,
    memory_total: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    disk: Option<DiskUsage>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiskUsage {
    free_bytes: u64,
    total_bytes: u64,
}

fn disk_usage(path: &std::path::Path) -> Option<DiskUsage> {
    let (free, total) = crate::files::volume::capacity(path).ok()?;
    (total > 0).then_some(DiskUsage {
        free_bytes: free.min(total),
        total_bytes: total,
    })
}

fn sample() -> Result<HostResources, String> {
    // System::new and the two specific refreshes don't enumerate processes.
    let mut system = sysinfo::System::new();
    system.refresh_cpu_usage();
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    system.refresh_cpu_usage();
    system.refresh_memory();
    let cpu = system.global_cpu_usage();
    let total = system.total_memory();
    if !cpu.is_finite() || system.cpus().is_empty() || total == 0 {
        return Err("Resource usage is unavailable.".into());
    }
    Ok(HostResources {
        cpu_percent: cpu.clamp(0.0, 100.0),
        cpu_count: system.cpus().len(),
        memory_used: system.used_memory().min(total),
        memory_total: total,
        disk: None,
    })
}

#[tauri::command]
pub async fn project_host_resources<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    include_disk: Option<bool>,
) -> Result<HostResources, String> {
    use tauri::Manager;
    person_window(&webview)?;
    // Only sample Misty's own volume on demand. No caller-supplied paths or mount names.
    let data_dir = include_disk
        .unwrap_or(false)
        .then(|| webview.app_handle().path().app_data_dir().ok())
        .flatten();
    tokio::task::spawn_blocking(move || {
        let mut usage = sample()?;
        usage.disk = data_dir.as_deref().and_then(disk_usage);
        Ok(usage)
    })
    .await
    .map_err(|_| "Resource usage is unavailable.".to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessUsageItem {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub name: String,
    pub kind: &'static str,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub stoppable: bool,
}

fn classify_process(name_lower: &str) -> &'static str {
    if matches!(
        name_lower,
        "claude"
            | "codex"
            | "gemini"
            | "opencode"
            | "cursor-agent"
            | "amp"
            | "goose"
            | "pi"
            | "kimi"
            | "muse"
    ) || name_lower.contains("claude")
        || name_lower.contains("codex")
        || name_lower.contains("gemini")
        || name_lower.starts_with("muse-bin-")
    {
        "agent"
    } else if name_lower.contains("msb")
        || name_lower.contains("misty-vm")
        || name_lower.contains("qemu")
    {
        "vm"
    } else if name_lower.contains("misty") {
        "misty"
    } else if matches!(
        name_lower,
        "zsh"
            | "bash"
            | "fish"
            | "sh"
            | "pwsh"
            | "powershell"
            | "cmd.exe"
            | "node"
            | "bun"
            | "deno"
            | "python"
            | "python3"
            | "cargo"
            | "rustc"
            | "go"
            | "vite"
            | "esbuild"
            | "tsc"
            | "ruby"
            | "java"
    ) {
        "shell"
    } else {
        "other"
    }
}

#[tauri::command]
pub async fn project_host_processes<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<Vec<ProcessUsageItem>, String> {
    person_window(&webview)?;
    tokio::task::spawn_blocking(|| {
        let mut system = sysinfo::System::new();
        let kind = sysinfo::ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory();
        system.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, kind);
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        system.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, kind);

        let self_pid = std::process::id();
        let mut items: Vec<ProcessUsageItem> = system
            .processes()
            .iter()
            .filter_map(|(pid, proc_info)| {
                let raw_pid = pid.as_u32();
                if raw_pid <= 1 {
                    return None;
                }
                let name = proc_info.name().to_string_lossy().trim().to_owned();
                if name.is_empty() {
                    return None;
                }
                let lower = name.to_ascii_lowercase();
                let cat = classify_process(&lower);
                let cpu = proc_info.cpu_usage();
                let mem = proc_info.memory();
                // Always include Misty/agent/shell/vm processes, plus top active other processes.
                if cat == "other" && cpu < 1.0 && mem < 64 * 1024 * 1024 {
                    return None;
                }
                Some(ProcessUsageItem {
                    pid: raw_pid,
                    parent_pid: proc_info.parent().map(|p| p.as_u32()),
                    name,
                    kind: cat,
                    cpu_percent: if cpu.is_finite() { cpu.max(0.0) } else { 0.0 },
                    memory_bytes: mem,
                    stoppable: raw_pid != self_pid && cat != "misty",
                })
            })
            .collect();

        items.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
        });
        items.truncate(120);
        Ok(items)
    })
    .await
    .map_err(|_| "Process usage is unavailable.".to_string())?
}

#[tauri::command]
pub async fn project_host_process_stop<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    pid: u32,
    force: Option<bool>,
) -> Result<(), String> {
    person_window(&webview)?;
    if pid <= 1 || pid == std::process::id() {
        return Err("Refused to stop system or Misty core process.".into());
    }
    let force_kill = force.unwrap_or(false);
    tokio::task::spawn_blocking(move || {
        #[cfg(unix)]
        {
            let sig = if force_kill { "-KILL" } else { "-TERM" };
            let out = std::process::Command::new("kill")
                .args([sig, &pid.to_string()])
                .output()
                .map_err(|e| format!("Couldn't signal process {pid}: {e}"))?;
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                return Err(if stderr.is_empty() {
                    format!("Couldn't stop process {pid}.")
                } else {
                    stderr
                });
            }
            Ok(())
        }
        #[cfg(windows)]
        {
            let mut cmd = std::process::Command::new("taskkill");
            cmd.args(["/PID", &pid.to_string(), "/T"]);
            if force_kill {
                cmd.arg("/F");
            }
            let out = cmd
                .output()
                .map_err(|e| format!("Couldn't stop process {pid}: {e}"))?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
            }
            Ok(())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

// Accept only a loopback origin printed by a development server. Never retain
// paths, queries, fragments, process names or other parts of the terminal line.
fn reported_ports(text: &str, ports: &mut BTreeMap<u16, String>) {
    static ORIGIN: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?im)\b(?:local|listening(?: on| at)?|running (?:on|at)|ready (?:on|at)|serving (?:on|at)|development server at)[ \t:]+(https?)://(localhost|127\.0\.0\.1|\[::1\]):([1-9][0-9]{0,4})(?:[/\s?#]|$)",
        ).expect("fixed development server origin pattern")
    });
    for found in ORIGIN.captures_iter(text) {
        let Ok(port) = found[3].parse::<u16>() else {
            continue;
        };
        if port >= 1024 {
            let scheme = found[1].to_ascii_lowercase();
            let host = found[2].to_ascii_lowercase();
            ports.insert(port, format!("{scheme}://{host}:{port}"));
        }
    }
}

fn local_listener(host: &str, port: u16) -> Option<String> {
    if port < 1024 {
        return None;
    }
    let host = match host {
        "localhost" | "127.0.0.1" => host,
        "::1" | "[::1]" => "[::1]",
        _ => return None,
    };
    Some(format!("http://{host}:{port}"))
}

// The existing footer consumes strings. The workspace inspector sends exact
// live shell ids and gets only origins associated with those same ids. This
// also lets it detect an older native shell without guessing associations.
#[derive(Serialize)]
#[serde(untagged)]
pub enum TerminalPorts {
    Origins(Vec<String>),
    Reports(Vec<PortReport>),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortReport {
    terminal_id: String,
    origin: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    local_preview: Option<bool>,
}

fn requested_shells(
    ids: Option<Vec<String>>,
    device: bool,
) -> Result<Option<BTreeSet<String>>, String> {
    let Some(ids) = ids else { return Ok(None) };
    if device
        || ids.iter().any(|id| {
            !id.starts_with(super::MODE_PREFIX)
                || id.len() <= super::MODE_PREFIX.len()
                || id.len() > 160
                || id.chars().any(char::is_control)
        })
    {
        return Err(super::ELSEWHERE.into());
    }
    Ok(Some(ids.into_iter().collect()))
}

#[tauri::command]
pub async fn project_terminal_ports<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    mode_scope: String,
    device: bool,
    terminal_ids: Option<Vec<String>>,
) -> Result<TerminalPorts, String> {
    person_window(&webview)?;
    let label = webview.label();
    let owner = ModeOwner::checked(label, &mode_scope).await?;
    let selected = requested_shells(terminal_ids, device)?;
    let mut reports = Vec::new();
    let mut ports = BTreeMap::new();
    if device {
        // Requested separately by the person. Never use this inventory for
        // background updates or to attribute a listener to a workspace.
        let listeners =
            crate::browser::agent_pages::agent_tab_close::browser_listening_ports().await?;
        for listener in listeners {
            if let Some(origin) = local_listener(&listener.host, listener.port) {
                ports.insert(listener.port, origin);
            }
        }
    } else {
        let sessions: Vec<_> = tracked()
            .iter()
            .filter(|(id, t)| {
                t.window == label
                    && t.mode.as_ref() == Some(&owner)
                    && selected.as_ref().is_none_or(|ids| ids.contains(*id))
            })
            .map(|(id, t)| (id.clone(), t.folder.clone()))
            .collect();
        for (id, folder) in sessions {
            let path = folder.to_string_lossy();
            if !owner.matches(label)
                || super::check_private_owner(&webview, &id).await.is_err()
                || (!path.is_empty()
                    && linked_path(&app, &owner.0, &path).await.as_ref() != Ok(&folder))
            {
                continue;
            }
            let reply = crate::host::current()?
                .request(ClientMessage::TerminalRead {
                    id: id.clone(),
                    lines: 128,
                })
                .await;
            let Ok(Reply::TerminalText { id: returned, text }) = reply else {
                continue;
            };
            if returned == id
                && (path.is_empty()
                    || linked_path(&app, &owner.0, &path).await.as_ref() == Ok(&folder))
                && tracked()
                    .get(&id)
                    .is_some_and(|t| t.mode.as_ref() == Some(&owner) && t.window == label)
            {
                if selected.is_some() {
                    let mut local = BTreeMap::new();
                    reported_ports(&text, &mut local);
                    let local_preview = (cfg!(target_os = "macos")
                        && !path.is_empty()
                        && !id.starts_with("mode-terminal-scratch-"))
                    .then_some(true);
                    reports.extend(local.into_values().map(|origin| PortReport {
                        terminal_id: id.clone(),
                        origin,
                        local_preview,
                    }));
                } else {
                    reported_ports(&text, &mut ports);
                }
            }
        }
    }
    if !owner.matches(label) {
        return Err(super::ELSEWHERE.into());
    }
    if selected.is_some() {
        Ok(TerminalPorts::Reports(reports))
    } else {
        Ok(TerminalPorts::Origins(ports.into_values().collect()))
    }
}

// The workspace map is a renderer hint. Only the person's live native shell
// inventory can authorize this page. No device-wide port scan, listener
// connection, network probe, file grant or agent session is needed.
pub(crate) async fn local_preview_owner(
    app: &tauri::AppHandle,
    caller: &tauri::Webview,
    scope: &str,
    terminal: &str,
    folder: &str,
    origin: &str,
) -> Result<impl Fn() -> bool + Send + 'static, String> {
    if folder.is_empty()
        || !std::path::Path::new(folder).is_absolute()
        || terminal.starts_with("mode-terminal-scratch-")
    {
        return Err(super::ELSEWHERE.into());
    }
    let TerminalPorts::Reports(reports) = project_terminal_ports(
        app.clone(),
        caller.clone(),
        scope.to_owned(),
        false,
        Some(vec![terminal.to_owned()]),
    )
    .await?
    else {
        return Err(super::ELSEWHERE.into());
    };
    if !reports.iter().any(|row| {
        row.local_preview == Some(true) && row.terminal_id == terminal && row.origin == origin
    }) {
        return Err(super::ELSEWHERE.into());
    }
    let label = caller.label().to_owned();
    let owner: ModeOwner = serde_json::from_str(scope).map_err(|_| super::ELSEWHERE)?;
    let terminal = terminal.to_owned();
    let folder = crate::project::workspace_folder(caller, &owner.0, folder).await?;
    let current = move || {
        owner.matches(&label)
            && tracked().get(&terminal).is_some_and(|shell| {
                shell.window == label
                    && shell.account == owner.0
                    && shell.mode.as_ref() == Some(&owner)
                    && shell.folder == folder
            })
    };
    if !current() {
        return Err(super::ELSEWHERE.into());
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_ports_never_fall_back_to_this_computer() {
        assert!(requested_shells(None, false).unwrap().is_none());
        assert!(requested_shells(Some(vec![]), false)
            .unwrap()
            .unwrap()
            .is_empty());
        assert!(requested_shells(Some(vec![]), true).is_err());
        for id in [
            "",
            "paired-private",
            "thread",
            "mode-terminal-",
            "mode-terminal-\n",
        ] {
            assert!(requested_shells(Some(vec![id.into()]), false).is_err());
        }
        let id = "mode-terminal-one";
        let selected = requested_shells(Some(vec![id.into(), id.into()]), false)
            .unwrap()
            .unwrap();
        assert_eq!(selected.len(), 1);
        assert!(selected.contains(id));
        assert!(!selected.contains("mode-terminal-other"));
        let origin = "http://localhost:5173";
        assert_eq!(
            serde_json::to_value(TerminalPorts::Origins(vec![origin.into()])).unwrap(),
            serde_json::json!([origin])
        );
        assert_eq!(
            serde_json::to_value(TerminalPorts::Reports(vec![PortReport {
                terminal_id: id.into(),
                origin: origin.into(),
                local_preview: None,
            }]))
            .unwrap(),
            serde_json::json!([{"terminalId":id,"origin":origin}])
        );
    }
    #[test]
    fn keeps_only_loopback_development_origins() {
        let mut ports = BTreeMap::new();
        reported_ports(
            "➜ Local: http://localhost:5173/?token=secret\n\
             Server listening on https://127.0.0.1:8000/api\n\
             Local: http://[::1]:8080#test\n\
             Local: http://localhost:5173\n\
             Local: http://127.0.0.1:65536\n\
             Local: http://localhost:80\n\
             Local: http://localhost:1234@example.org\n\
             Local: http://localhost.evil.test:7000/\n\
             Local: https://10.0.0.1:3333\n\
             curl http://localhost:9000\n",
            &mut ports,
        );
        assert_eq!(
            ports.into_values().collect::<Vec<_>>(),
            [
                "http://localhost:5173",
                "https://127.0.0.1:8000",
                "http://[::1]:8080"
            ]
        );
        assert_eq!(
            local_listener("::1", 8080).as_deref(),
            Some("http://[::1]:8080")
        );
        assert!(local_listener("192.168.1.1", 8080).is_none());
        assert!(local_listener("localhost", 22).is_none());
    }

    #[test]
    fn host_volume_reports_only_capacity_and_omits_unreadable_paths() {
        let dir = tempfile::tempdir().unwrap();
        let disk = disk_usage(dir.path()).unwrap();
        assert!(disk.free_bytes <= disk.total_bytes && disk.total_bytes > 0);
        let encoded = serde_json::to_value(disk).unwrap();
        assert_eq!(encoded.as_object().unwrap().len(), 2);
        assert!(encoded["freeBytes"].is_u64() && encoded["totalBytes"].is_u64());
        #[cfg(unix)]
        assert!(disk_usage(&dir.path().join("missing")).is_none());
    }

    #[test]
    fn samples_bounded_cpu_and_memory_without_a_process_inventory() {
        let snapshot = sample().unwrap();
        assert!((0.0..=100.0).contains(&snapshot.cpu_percent));
        assert!(snapshot.memory_total > 0 && snapshot.memory_used <= snapshot.memory_total);
    }
}
