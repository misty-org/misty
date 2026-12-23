//! Persistent SSH project & LSP bridge plus explicit-confirmation Linux `misty-agents` installer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use project::{LspEvent, LspInstallResult, LspLanguage, LspServerStatus, ProjectRequest, ProjectResponse};
use protocol::remote::{
    bootstrap_command, connect_with_options, explain, ssh_args_with_options, validate_target,
    Remote, RemoteHost, Remotes,
};
use protocol::{ClientMessage, HostError, HostEvent, Reply, SessionPaths};
use serde::Serialize;
use tauri::Manager;
use tokio::sync::Mutex as AsyncMutex;

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const SSH_PROBE_TIMEOUT: Duration = Duration::from_secs(10);

struct PooledSshBridge {
    host: RemoteHost,
}

fn ssh_pool() -> &'static AsyncMutex<HashMap<String, Arc<PooledSshBridge>>> {
    static POOL: OnceLock<AsyncMutex<HashMap<String, Arc<PooledSshBridge>>>> = OnceLock::new();
    POOL.get_or_init(|| AsyncMutex::new(HashMap::new()))
}

fn ssh_binary() -> Result<PathBuf, String> {
    which::which("ssh").map_err(|_| "OpenSSH (`ssh`) was not found in PATH.".to_string())
}

fn resolve_remote(paths: &SessionPaths, remote_key: &str) -> Result<Remote, String> {
    let list = Remotes::at(paths).list().unwrap_or_default();
    if let Some(found) = list
        .into_iter()
        .find(|item| item.name == remote_key || item.target == remote_key)
    {
        return Ok(found);
    }
    validate_target(remote_key)?;
    Ok(Remote {
        name: remote_key.to_owned(),
        target: remote_key.to_owned(),
        forward_agent: false,
        session: None,
    })
}

fn lsp_language_str(language: LspLanguage) -> &'static str {
    match language {
        LspLanguage::Typescript => "typescript",
        LspLanguage::Python => "python",
        LspLanguage::Rust => "rust",
        LspLanguage::Go => "go",
    }
}

async fn evict_bridge(remote_key: &str) {
    let removed = ssh_pool().lock().await.remove(remote_key);
    if let Some(entry) = removed {
        if let Ok(bridge) = Arc::try_unwrap(entry) {
            bridge.host.close().await;
        }
    }
}

async fn get_or_connect<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
) -> Result<Arc<PooledSshBridge>, String> {
    {
        let pool = ssh_pool().lock().await;
        if let Some(existing) = pool.get(remote_key) {
            return Ok(Arc::clone(existing));
        }
    }

    let paths = crate::host::current_paths()?;
    let remote = resolve_remote(&paths, remote_key)?;
    let ssh = ssh_binary()?;
    let connected = connect_with_options(
        &ssh,
        &paths,
        &remote.target,
        APP_VERSION,
        remote.forward_agent,
        remote.session.as_deref(),
    )
    .await
    .map_err(|err| format!("SSH host {} is unreachable: {err}", remote.name))?;

    let mut events = connected.client().events();
    let app_handle = app.clone();
    let key_owned = remote_key.to_owned();
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(HostEvent::ProjectLsp {
                    root, event_json, ..
                }) => {
                    if let Ok(event) = serde_json::from_str::<LspEvent>(&event_json) {
                        crate::editor::lsp::emit_remote_lsp_event(
                            &app_handle,
                            format!("ssh:{key_owned}:{root}"),
                            event,
                        );
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                _ => {}
            }
        }
        evict_bridge(&key_owned).await;
    });

    let pooled = Arc::new(PooledSshBridge { host: connected });
    ssh_pool()
        .lock()
        .await
        .insert(remote_key.to_owned(), Arc::clone(&pooled));
    Ok(pooled)
}

async fn ssh_request<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    message: ClientMessage,
) -> Result<Reply, String> {
    let bridge = get_or_connect(app, remote_key).await?;
    match bridge.host.client().request(message).await {
        Ok(reply) => Ok(reply),
        Err(HostError::Gone | HostError::Timeout) => {
            evict_bridge(remote_key).await;
            Err(format!(
                "SSH server {remote_key} went offline. Your edits remain safe locally."
            ))
        }
        Err(other) => Err(other.to_string()),
    }
}

pub async fn ssh_project_call<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    request: ProjectRequest,
) -> Result<ProjectResponse, String> {
    let request_json =
        serde_json::to_string(&request).map_err(|err| format!("Invalid request: {err}"))?;
    match ssh_request(
        app,
        remote_key,
        ClientMessage::ProjectCall {
            root: PathBuf::from(root),
            request_json,
        },
    )
    .await?
    {
        Reply::Json(raw) => serde_json::from_str(&raw)
            .map_err(|err| format!("Invalid remote project response: {err}")),
        _ => Err("Unexpected response from SSH host.".into()),
    }
}

pub async fn ssh_lsp_status<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    language: LspLanguage,
) -> Result<LspServerStatus, String> {
    match ssh_request(
        app,
        remote_key,
        ClientMessage::ProjectLspStatus {
            root: PathBuf::from(root),
            language: lsp_language_str(language).to_owned(),
        },
    )
    .await?
    {
        Reply::Json(raw) => serde_json::from_str(&raw)
            .map_err(|err| format!("Invalid remote LSP status: {err}")),
        _ => Err("Unexpected LSP status response from SSH host.".into()),
    }
}

pub async fn ssh_lsp_start<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    language: LspLanguage,
) -> Result<LspServerStatus, String> {
    match ssh_request(
        app,
        remote_key,
        ClientMessage::ProjectLspStart {
            root: PathBuf::from(root),
            language: lsp_language_str(language).to_owned(),
        },
    )
    .await?
    {
        Reply::Json(raw) => serde_json::from_str(&raw)
            .map_err(|err| format!("Invalid remote LSP start response: {err}")),
        _ => Err("Unexpected LSP start response from SSH host.".into()),
    }
}

pub async fn ssh_lsp_send<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    language: LspLanguage,
    message: String,
) -> Result<(), String> {
    ssh_request(
        app,
        remote_key,
        ClientMessage::ProjectLspSend {
            root: PathBuf::from(root),
            language: lsp_language_str(language).to_owned(),
            message,
        },
    )
    .await?;
    Ok(())
}

pub async fn ssh_lsp_stop<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    language: LspLanguage,
) -> Result<(), String> {
    ssh_request(
        app,
        remote_key,
        ClientMessage::ProjectLspStop {
            root: PathBuf::from(root),
            language: lsp_language_str(language).to_owned(),
        },
    )
    .await?;
    Ok(())
}

pub async fn ssh_lsp_install<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    language: LspLanguage,
) -> Result<LspInstallResult, String> {
    match ssh_request(
        app,
        remote_key,
        ClientMessage::ProjectLspInstall {
            root: PathBuf::from(root),
            language: lsp_language_str(language).to_owned(),
        },
    )
    .await?
    {
        Reply::Json(raw) => serde_json::from_str(&raw)
            .map_err(|err| format!("Invalid remote LSP install response: {err}")),
        _ => Err("Unexpected LSP install response from SSH host.".into()),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshHostProbe {
    pub remote: String,
    pub target: String,
    pub reachable: bool,
    pub os: Option<String>,
    pub arch: Option<String>,
    pub host_installed: bool,
    pub host_running: bool,
    pub can_install: bool,
    pub install_summary: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshHostInstallResult {
    pub installed: bool,
    pub running: bool,
    pub message: String,
}

async fn run_ssh_command(
    ssh: &Path,
    target: &str,
    forward_agent: bool,
    command: &str,
) -> Result<(bool, String, String), String> {
    let args = ssh_args_with_options(target, None, command, forward_agent);
    let output = tokio::time::timeout(
        SSH_PROBE_TIMEOUT,
        tokio::process::Command::new(ssh)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output(),
    )
    .await
    .map_err(|_| "Timed out connecting to SSH server.".to_string())?
    .map_err(|err| format!("Failed launching ssh: {err}"))?;

    Ok((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    ))
}

#[tauri::command]
pub async fn project_ssh_probe<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    remote: String,
) -> Result<SshHostProbe, String> {
    super::person_window(&webview)?;
    let paths = crate::host::current_paths()?;
    let resolved = resolve_remote(&paths, &remote)?;
    let session = resolved
        .session
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&paths.session);
    protocol::paths::validate_name(&paths.channel)?;
    protocol::paths::validate_name(session)?;
    let ssh = ssh_binary()?;
    let install_summary = format!(
        "Install and start misty-agents under ~/.misty/shared/host/{}/{}/remote/misty-agents",
        paths.channel, session
    );

    let probe_cmd = format!(
        "uname -s && uname -m && if [ -x \"${{MISTY_DATA_ROOT:-$HOME}}/.misty/shared/host/{}/{}/remote/misty-agents\" ]; then echo INSTALLED; else echo MISSING; fi",
        paths.channel, session
    );

    let (ok, stdout, stderr) =
        match run_ssh_command(&ssh, &resolved.target, resolved.forward_agent, &probe_cmd).await {
            Ok(out) => out,
            Err(err) => {
                return Ok(SshHostProbe {
                    remote: resolved.name,
                    target: resolved.target,
                    reachable: false,
                    os: None,
                    arch: None,
                    host_installed: false,
                    host_running: false,
                    can_install: false,
                    install_summary,
                    error: Some(err),
                });
            }
        };

    if !ok {
        return Ok(SshHostProbe {
            remote: resolved.name,
            target: resolved.target,
            reachable: false,
            os: None,
            arch: None,
            host_installed: false,
            host_running: false,
            can_install: false,
            install_summary,
            error: Some(explain(&stderr).map(str::to_owned).unwrap_or(stderr)),
        });
    }

    let mut lines = stdout.lines();
    let os = lines.next().map(str::trim).map(str::to_owned);
    let arch = lines.next().map(str::trim).map(str::to_owned);
    let host_installed = lines.next().is_some_and(|line| line.trim() == "INSTALLED");
    let is_linux = os.as_deref() == Some("Linux");
    let supported_arch = matches!(arch.as_deref(), Some("x86_64" | "aarch64" | "arm64"));

    let host_running = if host_installed {
        matches!(
            ssh_request(webview.app_handle(), &remote, ClientMessage::Ping).await,
            Ok(Reply::Pong)
        )
    } else {
        false
    };

    Ok(SshHostProbe {
        remote: resolved.name,
        target: resolved.target,
        reachable: true,
        os,
        arch,
        host_installed,
        host_running,
        can_install: is_linux && supported_arch,
        install_summary,
        error: None,
    })
}

/// Installs/bootstraps `misty-agents` on a Linux SSH server ONLY after explicit user confirmation.
#[tauri::command]
pub async fn project_ssh_install_host<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    remote: String,
) -> Result<SshHostInstallResult, String> {
    super::person_window(&webview)?;
    let paths = crate::host::current_paths()?;
    let resolved = resolve_remote(&paths, &remote)?;
    let session = resolved
        .session
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&paths.session);
    protocol::paths::validate_name(&paths.channel)?;
    protocol::paths::validate_name(session)?;
    let ssh = ssh_binary()?;

    // Verify target is Linux first before running installation steps.
    let (os_ok, os_out, os_err) =
        run_ssh_command(&ssh, &resolved.target, resolved.forward_agent, "uname -sm").await?;
    if !os_ok {
        return Err(explain(&os_err)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Couldn't reach SSH server: {os_err}")));
    }
    if !os_out.starts_with("Linux ") {
        return Err(format!(
            "Automatic remote installation currently supports Linux SSH servers first (detected: {os_out})."
        ));
    }

    // If a locally staged Linux misty-agents binary is configured, stream it over SSH stdin securely.
    let staged_linux_bin = std::env::var_os("MISTY_LINUX_AGENTS_BIN")
        .map(PathBuf::from)
        .filter(|path| path.is_file());
    let remote_dir = format!(
        "${{MISTY_DATA_ROOT:-$HOME}}/.misty/shared/host/{}/{}/remote",
        paths.channel, session
    );
    let remote_bin = format!("{remote_dir}/misty-agents");

    if let Some(local_bin) = staged_linux_bin {
        let bytes = tokio::fs::read(&local_bin)
            .await
            .map_err(|err| format!("Failed reading local Linux misty-agents binary: {err}"))?;
        let upload_cmd = format!(
            "mkdir -p \"{remote_dir}\" && cat > \"{remote_bin}.tmp\" && chmod 700 \"{remote_bin}.tmp\" && mv \"{remote_bin}.tmp\" \"{remote_bin}\""
        );
        let args = ssh_args_with_options(&resolved.target, None, &upload_cmd, resolved.forward_agent);
        let mut child = tokio::process::Command::new(&ssh)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| format!("Failed launching ssh upload: {err}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            use tokio::io::AsyncWriteExt as _;
            stdin
                .write_all(&bytes)
                .await
                .map_err(|err| format!("Failed streaming binary over ssh: {err}"))?;
        }
        let status = child
            .wait_with_output()
            .await
            .map_err(|err| format!("Upload failed: {err}"))?;
        if !status.status.success() {
            let err = String::from_utf8_lossy(&status.stderr).trim().to_owned();
            return Err(format!("Failed uploading misty-agents to server: {err}"));
        }
    }

    // Run bootstrap command to link existing PATH binary (if not uploaded) and start host daemon.
    let cmd = bootstrap_command(&paths.channel, session)?;
    let (boot_ok, _boot_out, boot_err) =
        run_ssh_command(&ssh, &resolved.target, resolved.forward_agent, &cmd).await?;
    if !boot_ok {
        return Ok(SshHostInstallResult {
            installed: false,
            running: false,
            message: if boot_err.is_empty() {
                "Could not start misty-agents on the SSH server. Make sure misty-agents is installed on the server or set MISTY_LINUX_AGENTS_BIN.".into()
            } else {
                boot_err
            },
        });
    }

    // Re-check bridge responsiveness after brief startup pause.
    tokio::time::sleep(Duration::from_millis(600)).await;
    evict_bridge(&remote).await;
    let running = matches!(
        ssh_request(webview.app_handle(), &remote, ClientMessage::Ping).await,
        Ok(Reply::Pong)
    );
    Ok(SshHostInstallResult {
        installed: true,
        running,
        message: if running {
            format!("misty-agents is installed and running on {}.", resolved.name)
        } else {
            format!(
                "Installed misty-agents on {}. Start or enable its systemd user service if it is still coming online.",
                resolved.name
            )
        },
    })
}
