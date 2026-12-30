//! Dev-server port forwarding from an SSH or paired project host to local `127.0.0.1:<local_port>`.
//!
//! Strictly forwards loopback dev-server ports (`>= 1024`), tracks owned `Child` handles under
//! opaque random IDs (`pf_<uuid>`), and only ever terminates processes owned by this manager.

use std::collections::HashMap;
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::clock::now_ms;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ForwardedPortEntry {
    pub id: String,
    pub host: String,
    pub remote_port: u16,
    pub local_port: u16,
    pub local_url: String,
    pub label: String,
    pub started_at_ms: i64,
    pub active: bool,
}

struct ActiveForward {
    entry: ForwardedPortEntry,
    child: Child,
}

static FORWARDS: LazyLock<Mutex<HashMap<String, ActiveForward>>> = LazyLock::new(Mutex::default);

fn validate_port(port: u16, label: &str) -> Result<u16, String> {
    if port < 1024 {
        return Err(format!(
            "{label} must be an unprivileged dev port (1024-65535)."
        ));
    }
    Ok(port)
}

fn validate_host(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 255
        || trimmed.starts_with('-')
        || trimmed.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, '\0' | ';' | '|' | '&' | '$' | '`' | '\'' | '"' | '\\')
        })
    {
        return Err(
            "Enter a valid SSH host or alias (for example `user@host` or an SSH config host)."
                .into(),
        );
    }
    Ok(trimmed.to_owned())
}

fn pick_free_local_port(preferred: Option<u16>) -> Result<u16, String> {
    if let Some(p) = preferred {
        validate_port(p, "Local port")?;
        if TcpListener::bind(("127.0.0.1", p)).is_ok() {
            return Ok(p);
        }
        return Err(format!("Local port {p} is already in use."));
    }
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| format!("Couldn't allocate a free local port: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Couldn't read allocated port: {e}"))?
        .port();
    Ok(port)
}

fn terminate_owned_child(child: &mut Child) {
    // Only ever terminates a `Child` handle owned by this manager and not yet reaped.
    if child.try_wait().ok().flatten().is_some() {
        return;
    }
    #[cfg(unix)]
    {
        let pid = child.id() as libc::pid_t;
        if pid > 0 {
            // SAFETY: `child` is still owned and unreaped by this process, so `pid` cannot have
            // been recycled by the OS yet.
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
            let deadline = Instant::now() + Duration::from_millis(500);
            while Instant::now() < deadline {
                if child.try_wait().ok().flatten().is_some() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn start_port_forward(
    host: &str,
    remote_port: u16,
    local_port: Option<u16>,
    label: Option<&str>,
) -> Result<ForwardedPortEntry, String> {
    let host = validate_host(host)?;
    validate_port(remote_port, "Remote port")?;
    let local_port = pick_free_local_port(local_port)?;
    let spec = format!("127.0.0.1:{local_port}:127.0.0.1:{remote_port}");
    let mut cmd = Command::new("ssh");
    cmd.args([
        "-N",
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "ExitOnForwardFailure=yes",
        "-o",
        "ServerAliveInterval=30",
        "-L",
        &spec,
        "--",
        &host,
    ])
    .env("GIT_TERMINAL_PROMPT", "0")
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Couldn't start SSH port forward: {e}"))?;

    // Brief check to catch immediate handshake/bind failures cleanly.
    std::thread::sleep(Duration::from_millis(350));
    if let Ok(Some(status)) = child.try_wait() {
        let mut stderr = String::new();
        if let Some(mut pipe) = child.stderr.take() {
            use std::io::Read;
            let _ = pipe.read_to_string(&mut stderr);
        }
        let detail = stderr.trim();
        return Err(if detail.is_empty() {
            format!(
                "SSH port forward exited immediately ({status}). Confirm host key and SSH access."
            )
        } else {
            format!("SSH port forward failed: {detail}")
        });
    }

    let id = format!("pf_{}", uuid::Uuid::new_v4().simple());
    let entry = ForwardedPortEntry {
        id: id.clone(),
        host: host.clone(),
        remote_port,
        local_port,
        local_url: format!("http://127.0.0.1:{local_port}"),
        label: label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{host}:{remote_port}")),
        started_at_ms: now_ms(),
        active: true,
    };

    FORWARDS.lock().unwrap_or_else(|e| e.into_inner()).insert(
        id,
        ActiveForward {
            entry: entry.clone(),
            child,
        },
    );

    Ok(entry)
}

pub fn list_port_forwards() -> Vec<ForwardedPortEntry> {
    let mut map = FORWARDS.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    for item in map.values_mut() {
        if item.entry.active {
            if let Ok(Some(_)) = item.child.try_wait() {
                item.entry.active = false;
            }
        }
        out.push(item.entry.clone());
    }
    out.sort_by_key(|e| std::cmp::Reverse(e.started_at_ms));
    out
}

pub fn stop_port_forward(id: &str) -> Result<(), String> {
    let trimmed = id.trim();
    if trimmed.is_empty() || !trimmed.starts_with("pf_") {
        return Err("Specify a valid forward `id` returned by ports.forward.".into());
    }
    let removed = {
        let mut map = FORWARDS.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(trimmed)
    };
    let Some(mut item) = removed else {
        return Err(format!("No tracked port forward found for `{trimmed}`."));
    };
    terminate_owned_child(&mut item.child);
    Ok(())
}

pub fn stop_all_port_forwards() {
    let drained: Vec<ActiveForward> = {
        let mut map = FORWARDS.lock().unwrap_or_else(|e| e.into_inner());
        map.drain().map(|(_, item)| item).collect()
    };
    for mut item in drained {
        terminate_owned_child(&mut item.child);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_hosts_and_privileged_ports() {
        assert!(validate_host("").is_err());
        assert!(validate_host("-oProxyCommand=id").is_err());
        assert!(validate_host("host name").is_err());
        assert!(validate_host("host;id").is_err());
        assert!(validate_host("user@dev.example.com").is_ok());
        assert!(validate_port(80, "Remote port").is_err());
        assert!(validate_port(1023, "Remote port").is_err());
        assert!(validate_port(3000, "Remote port").is_ok());
    }

    #[test]
    fn refuses_untracked_or_raw_pid_ids() {
        assert!(stop_port_forward("").is_err());
        assert!(stop_port_forward("pf_pid_1").is_err());
        assert!(stop_port_forward("pf_00000000000000000000000000000000").is_err());
    }
}
