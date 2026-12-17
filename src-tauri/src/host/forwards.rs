use std::collections::HashMap;
use std::io::Read as _;
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;

use super::commands::person_window;

const MAX_FORWARDS: usize = 32;
const MIN_PORT: u16 = 1024;
const STARTUP_CHECK_MS: u64 = 200;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActivePortForward {
    pub id: String,
    pub target: String,
    pub local_port: u16,
    pub remote_port: u16,
    pub pid: Option<u32>,
}

struct ManagedForward {
    info: ActivePortForward,
    child: Child,
}

static FORWARDS: LazyLock<Mutex<HashMap<String, ManagedForward>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn forwards() -> std::sync::MutexGuard<'static, HashMap<String, ManagedForward>> {
    FORWARDS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn prune_exited(map: &mut HashMap<String, ManagedForward>) {
    map.retain(|_, entry| matches!(entry.child.try_wait(), Ok(None)));
}

pub(crate) fn validate_forward(
    id: &str,
    target: &str,
    local_port: u16,
    remote_port: u16,
) -> Result<String, String> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err("Invalid port forward identifier.".into());
    }
    let clean = target.trim();
    if clean.is_empty()
        || clean.starts_with('-')
        || clean.chars().any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err("Invalid SSH target.".into());
    }
    protocol::remote::validate_target(clean)?;
    if local_port < MIN_PORT || remote_port < MIN_PORT {
        return Err("Ports must be integers between 1024 and 65535.".into());
    }
    Ok(clean.to_owned())
}

pub(crate) fn build_forward_args(target: &str, local_port: u16, remote_port: u16) -> Vec<String> {
    vec![
        "-N".into(),
        "-T".into(),
        "-o".into(),
        "ExitOnForwardFailure=yes".into(),
        "-o".into(),
        "BatchMode=yes".into(),
        "-L".into(),
        format!("127.0.0.1:{local_port}:127.0.0.1:{remote_port}"),
        "--".into(),
        target.into(),
    ]
}

pub fn stop_all() {
    let entries: Vec<ManagedForward> = {
        let mut map = forwards();
        map.drain().map(|(_, entry)| entry).collect()
    };
    for mut entry in entries {
        let _ = entry.child.kill();
        let _ = entry.child.wait();
    }
}

#[tauri::command]
pub async fn host_remote_forward_list(
    webview: tauri::Webview,
) -> Result<Vec<ActivePortForward>, String> {
    person_window(&webview)?;
    let mut map = forwards();
    prune_exited(&mut map);
    let mut list: Vec<ActivePortForward> = map.values().map(|entry| entry.info.clone()).collect();
    list.sort_by(|a, b| a.local_port.cmp(&b.local_port).then_with(|| a.id.cmp(&b.id)));
    Ok(list)
}

#[allow(
    clippy::disallowed_methods,
    reason = "spawns OpenSSH local loopback port forward with validated target and -- separator"
)]
#[tauri::command]
pub async fn host_remote_forward_start(
    webview: tauri::Webview,
    id: String,
    target: String,
    local_port: u16,
    remote_port: u16,
) -> Result<ActivePortForward, String> {
    person_window(&webview)?;
    let clean_target = validate_forward(&id, &target, local_port, remote_port)?;
    {
        let mut map = forwards();
        prune_exited(&mut map);
        if map.contains_key(&id) {
            return Err("That port forward is already running.".into());
        }
        if map.values().any(|entry| entry.info.local_port == local_port) {
            return Err(format!("Local port {local_port} is already forwarded."));
        }
        if map.len() >= MAX_FORWARDS {
            return Err("Stop an existing port forward before starting another.".into());
        }
    }

    let args = build_forward_args(&clean_target, local_port, remote_port);
    let child = Command::new("ssh")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start SSH port forward: {error}"))?;

    let info = ActivePortForward {
        id: id.clone(),
        target: clean_target,
        local_port,
        remote_port,
        pid: Some(child.id()),
    };

    {
        let mut map = forwards();
        map.insert(
            id.clone(),
            ManagedForward {
                info: info.clone(),
                child,
            },
        );
    }

    tokio::time::sleep(Duration::from_millis(STARTUP_CHECK_MS)).await;

    let failed = {
        let mut map = forwards();
        if let Some(entry) = map.get_mut(&id) {
            match entry.child.try_wait() {
                Ok(Some(status)) => {
                    let mut removed = map.remove(&id);
                    let mut detail = String::new();
                    if let Some(ref mut managed) = removed {
                        if let Some(mut stderr) = managed.child.stderr.take() {
                            let mut buf = [0u8; 512];
                            if let Ok(n) = stderr.read(&mut buf) {
                                detail = String::from_utf8_lossy(&buf[..n]).trim().to_owned();
                            }
                        }
                    }
                    Some(if detail.is_empty() {
                        format!("SSH port forward exited ({status}).")
                    } else {
                        format!("SSH port forward failed: {detail}")
                    })
                }
                Ok(None) => None,
                Err(error) => {
                    map.remove(&id);
                    Some(format!("Could not verify SSH port forward: {error}"))
                }
            }
        } else {
            Some("Port forward was stopped while starting.".into())
        }
    };

    if let Some(message) = failed {
        return Err(message);
    }
    Ok(info)
}

#[tauri::command]
pub async fn host_remote_forward_stop(
    webview: tauri::Webview,
    id: String,
) -> Result<bool, String> {
    person_window(&webview)?;
    let removed = forwards().remove(&id);
    if let Some(mut entry) = removed {
        let _ = tokio::task::spawn_blocking(move || {
            let _ = entry.child.kill();
            let _ = entry.child.wait();
        })
        .await;
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_forward_inputs_and_rejects_flag_injection() {
        assert_eq!(
            validate_forward("fwd-1", "dev@buildbox.internal", 8080, 3000).unwrap(),
            "dev@buildbox.internal"
        );
        assert!(validate_forward("", "dev@buildbox", 8080, 3000).is_err());
        assert!(validate_forward("fwd bad", "dev@buildbox", 8080, 3000).is_err());
        assert!(validate_forward("fwd-1", "-oProxyCommand=sh", 8080, 3000).is_err());
        assert!(validate_forward("fwd-1", "dev@box -L 1:2:3", 8080, 3000).is_err());
        assert!(validate_forward("fwd-1", "dev@box", 80, 3000).is_err());
        assert!(validate_forward("fwd-1", "dev@box", 8080, 443).is_err());
    }

    #[test]
    fn builds_loopback_only_ssh_args_with_separator() {
        let args = build_forward_args("dev@buildbox", 8080, 3000);
        assert_eq!(
            args,
            vec![
                "-N",
                "-T",
                "-o",
                "ExitOnForwardFailure=yes",
                "-o",
                "BatchMode=yes",
                "-L",
                "127.0.0.1:8080:127.0.0.1:3000",
                "--",
                "dev@buildbox",
            ]
        );
    }
}
