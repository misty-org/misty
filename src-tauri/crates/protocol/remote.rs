// Parts copied from Herdr (https://github.com/herdrdev/herdr, src/remote/attach.rs and src/remote.rs, commit
// fc0f99a5): the non-interactive SSH options, the multiplexed connection's options and the hints read from SSH's
// errors, licensed under the Apache License, Version 2.0. Changed by Misty: the host's protocol runs over the SSH
// child's stdio to `misty-agents host bridge` on the other computer, its remotes are kept in the host's folder,
// and nothing is installed there. See NOTICE.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt as _;

use crate::client::HostClient;
use crate::messages::{ClientKind, HostError};
use crate::paths::{validate_name, SessionPaths};

pub const REMOTES_FILE: &str = "remotes.json";
pub const CONTROL_PERSIST_SECONDS: u32 = 60;
const MOST_TARGET: usize = 255;
const MOST_NAME: usize = 64;
const MOST_REMOTES: usize = 64;
const KEPT_ERRORS: usize = 8 * 1024;
#[cfg(unix)]
const CONTROL_NAME: &str = "ssh-%C";
const EXIT_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remote {
    pub name: String,
    pub target: String,
    #[serde(default)]
    pub forward_agent: bool,
    #[serde(default)]
    pub session: Option<String>,
}

pub fn validate_target(target: &str) -> Result<(), String> {
    let rest = target.strip_prefix("ssh://").unwrap_or(target);
    let fine = !rest.is_empty()
        && target.len() <= MOST_TARGET
        && !rest.starts_with('-')
        && rest.chars().all(|ch| {
            ch.is_ascii_alphanumeric()
                || matches!(ch, '@' | '.' | '_' | '-' | ':' | '[' | ']' | '%')
        })
        && rest.matches('@').count() <= 1;
    if fine {
        Ok(())
    } else {
        Err(format!(
            "{target:?} isn't a device SSH can reach: write it as host, user@host or ssh://user@host:port"
        ))
    }
}

fn validate_remote_name(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MOST_NAME || name.chars().any(char::is_control) {
        return Err("a remote's name is 1 to 64 characters".into());
    }
    Ok(())
}

pub struct Remotes {
    path: PathBuf,
}

impl Remotes {
    pub fn at(paths: &SessionPaths) -> Self {
        Self {
            path: paths.dir.join(REMOTES_FILE),
        }
    }

    #[allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "the remotes file lives in the host's own folder, which no grant covers"
    )]
    pub fn list(&self) -> io::Result<Vec<Remote>> {
        match std::fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error),
        }
    }

    pub fn add(&self, remote: Remote) -> io::Result<Vec<Remote>> {
        validate_remote_name(&remote.name).map_err(io::Error::other)?;
        validate_target(&remote.target).map_err(io::Error::other)?;
        if let Some(session) = remote.session.as_deref().filter(|s| !s.is_empty()) {
            validate_name(session).map_err(io::Error::other)?;
        }
        let remote = Remote {
            name: remote.name.trim().to_owned(),
            target: remote.target,
            forward_agent: remote.forward_agent,
            session: remote.session.and_then(|s| {
                let t = s.trim().to_owned();
                (!t.is_empty()).then_some(t)
            }),
        };
        let mut remotes = self.list()?;
        remotes.retain(|kept| kept.name != remote.name);
        if remotes.len() >= MOST_REMOTES {
            return Err(io::Error::other("a device keeps at most 64 remotes"));
        }
        remotes.push(remote);
        self.save(&remotes)?;
        Ok(remotes)
    }

    pub fn remove(&self, name: &str) -> io::Result<bool> {
        let mut remotes = self.list()?;
        let before = remotes.len();
        remotes.retain(|kept| kept.name != name);
        if remotes.len() == before {
            return Ok(false);
        }
        self.save(&remotes)?;
        Ok(true)
    }

    #[allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "the remotes file lives in the host's own folder, which no grant covers"
    )]
    fn save(&self, remotes: &[Remote]) -> io::Result<()> {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| io::Error::other("the remotes file has no folder"))?;
        std::fs::create_dir_all(parent)?;
        let bytes = serde_json::to_vec_pretty(remotes).map_err(io::Error::other)?;
        let temporary = self
            .path
            .with_extension(format!("json.{}", std::process::id()));
        {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let mut file = options.open(&temporary)?;
            io::Write::write_all(&mut file, &bytes)?;
            file.sync_all()?;
        }
        std::fs::rename(&temporary, &self.path)
    }
}

#[cfg(unix)]
pub fn control_path() -> PathBuf {
    let uid = unsafe { libc::getuid() };
    PathBuf::from(format!("/tmp/misty-{uid}")).join(CONTROL_NAME)
}

pub fn bridge_command(channel: &str, session: &str) -> Result<String, String> {
    validate_name(channel)?;
    validate_name(session)?;
    Ok(format!(
        "sh -c 'exec \"${{MISTY_DATA_ROOT:-$HOME}}/.misty/shared/host/{channel}/{session}/remote/misty-agents\" host bridge --session {session} --channel {channel}'"
    ))
}

pub fn bootstrap_command(channel: &str, session: &str) -> Result<String, String> {
    validate_name(channel)?;
    validate_name(session)?;
    Ok(format!(
        "mkdir -p \"${{MISTY_DATA_ROOT:-$HOME}}/.misty/shared/host/{channel}/{session}/remote\" && \
if command -v misty-agents >/dev/null 2>&1; then \
ln -sf \"$(command -v misty-agents)\" \"${{MISTY_DATA_ROOT:-$HOME}}/.misty/shared/host/{channel}/{session}/remote/misty-agents\"; \
fi && \
\"${{MISTY_DATA_ROOT:-$HOME}}/.misty/shared/host/{channel}/{session}/remote/misty-agents\" host --session {session} --channel {channel} &"
    ))
}

#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "lists named host sessions inside Misty's own host folder"
)]
pub fn list_local_sessions(channel: &str) -> Vec<String> {
    if validate_name(channel).is_err() {
        return Vec::new();
    }
    let Some(root) = crate::paths::misty_root() else {
        return Vec::new();
    };
    let dir = crate::paths::host_root(&root, channel);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| validate_name(name).is_ok())
        .collect();
    names.sort();
    names
}

pub fn ssh_command(target: &str, bridge: Option<(&str, &str)>) -> Result<String, String> {
    ssh_command_with_options(target, bridge, false)
}

pub fn ssh_command_with_options(
    target: &str,
    bridge: Option<(&str, &str)>,
    forward_agent: bool,
) -> Result<String, String> {
    validate_target(target)?;
    let mut parts = vec![
        "ssh".to_owned(),
        "-o".to_owned(),
        "ServerAliveInterval=15".to_owned(),
        "-o".to_owned(),
        "ServerAliveCountMax=4".to_owned(),
    ];
    if forward_agent {
        parts.push("-A".to_owned());
        parts.push("-o".to_owned());
        parts.push("ForwardAgent=yes".to_owned());
    }
    if let Some((channel, session)) = bridge {
        let cmd = bridge_command(channel, session)?;
        parts.push("-t".to_owned());
        parts.push("--".to_owned());
        parts.push(target.to_owned());
        parts.push(format!("'{}'", cmd.replace('\'', "'\\''")));
    } else {
        parts.push("--".to_owned());
        parts.push(target.to_owned());
    }
    Ok(parts.join(" "))
}

pub fn ssh_args(target: &str, control: Option<&Path>, command: &str) -> Vec<String> {
    ssh_args_with_options(target, control, command, false)
}

pub fn ssh_args_with_options(
    target: &str,
    control: Option<&Path>,
    command: &str,
    forward_agent: bool,
) -> Vec<String> {
    let mut args: Vec<String> = [
        "-T",
        "-C",
        "-o",
        "BatchMode=yes",
        "-o",
        "NumberOfPasswordPrompts=0",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "ConnectTimeout=10",
        "-o",
        "ConnectionAttempts=1",
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "ServerAliveCountMax=4",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    if forward_agent {
        args.extend([
            "-A".to_owned(),
            "-o".to_owned(),
            "ForwardAgent=yes".to_owned(),
        ]);
    }
    if let Some(control) = control {
        args.extend([
            "-o".to_owned(),
            "ControlMaster=auto".to_owned(),
            "-o".to_owned(),
            format!("ControlPersist={CONTROL_PERSIST_SECONDS}"),
            "-o".to_owned(),
            format!("ControlPath={}", control.display()),
        ]);
    }
    args.extend(["--".to_owned(), target.to_owned(), command.to_owned()]);
    args
}

pub fn ssh_args_with_identity(
    target: &str,
    command: &str,
    identity_file: &Path,
    known_hosts_file: Option<&Path>,
) -> Vec<String> {
    let mut args: Vec<String> = [
        "-T",
        "-C",
        "-o",
        "BatchMode=yes",
        "-o",
        "NumberOfPasswordPrompts=0",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "IdentitiesOnly=yes",
        "-o",
        "ForwardAgent=no",
        "-o",
        "ControlMaster=no",
        "-o",
        "ConnectTimeout=10",
        "-o",
        "ConnectionAttempts=1",
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "ServerAliveCountMax=4",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    args.extend(["-i".to_owned(), identity_file.display().to_string()]);
    if let Some(kh) = known_hosts_file {
        args.extend([
            "-o".to_owned(),
            format!("UserKnownHostsFile={}", kh.display()),
            "-o".to_owned(),
            "GlobalKnownHostsFile=/dev/null".to_owned(),
        ]);
    }
    args.extend(["--".to_owned(), target.to_owned(), command.to_owned()]);
    args
}

pub fn explain(stderr: &str) -> Option<&'static str> {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("host key verification failed")
        || lower.contains("remote host identification has changed")
    {
        return Some("SSH doesn't know that device's key yet: connect to it once with ssh in a terminal and accept its key");
    }
    if lower.contains("permission denied")
        && (lower.contains("publickey")
            || lower.contains("keyboard-interactive")
            || lower.contains("password"))
    {
        return Some("SSH couldn't sign in to that device: add your key to ssh-agent with ssh-add, then try again");
    }
    if lower.contains("no such file or directory") || lower.contains("not found") {
        return Some(
            "Misty isn't set up on that device: open Misty there and sign in to the same account",
        );
    }
    if lower.contains("the host isn't running") {
        return Some("Misty's agents host isn't running on that device");
    }
    if lower.contains("could not resolve hostname")
        || lower.contains("connection refused")
        || lower.contains("timed out")
    {
        return Some("SSH couldn't reach that device");
    }
    None
}

pub struct RemoteHost {
    client: HostClient,
    child: tokio::process::Child,
}

impl RemoteHost {
    pub fn client(&self) -> &HostClient {
        &self.client
    }

    pub async fn close(mut self) {
        let _ = self.child.start_kill();
        let _ = self.child.wait().await;
    }
}

pub async fn connect(
    local: &SessionPaths,
    target: &str,
    app_version: &str,
) -> Result<RemoteHost, HostError> {
    connect_with_options(Path::new("ssh"), local, target, app_version, false, None).await
}

pub async fn connect_with(
    ssh: &Path,
    local: &SessionPaths,
    target: &str,
    app_version: &str,
) -> Result<RemoteHost, HostError> {
    connect_with_options(ssh, local, target, app_version, false, None).await
}

pub async fn connect_with_options(
    ssh: &Path,
    local: &SessionPaths,
    target: &str,
    app_version: &str,
    forward_agent: bool,
    session_override: Option<&str>,
) -> Result<RemoteHost, HostError> {
    validate_target(target).map_err(HostError::Denied)?;
    let session = session_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(local.session.as_str());
    let command = bridge_command(&local.channel, session).map_err(HostError::Denied)?;
    #[cfg(unix)]
    let control = {
        let control = control_path();
        if let Some(parent) = control.parent() {
            private_folder(parent).map_err(|error| HostError::Failed(error.to_string()))?;
        }
        Some(control)
    };
    #[cfg(not(unix))]
    let control: Option<PathBuf> = None;
    let args = ssh_args_with_options(target, control.as_deref(), &command, forward_agent);
    connect_with_args(ssh, &args, app_version).await
}

pub async fn connect_with_identity(
    ssh: &Path,
    local: &SessionPaths,
    target: &str,
    app_version: &str,
    identity_file: &Path,
    known_hosts_file: Option<&Path>,
    session_override: Option<&str>,
) -> Result<RemoteHost, HostError> {
    validate_target(target).map_err(HostError::Denied)?;
    let session = session_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(local.session.as_str());
    let command = bridge_command(&local.channel, session).map_err(HostError::Denied)?;
    let args = ssh_args_with_identity(target, &command, identity_file, known_hosts_file);
    connect_with_args(ssh, &args, app_version).await
}

async fn connect_with_args(
    ssh: &Path,
    args: &[String],
    app_version: &str,
) -> Result<RemoteHost, HostError> {
    let mut child = tokio::process::Command::new(ssh)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| HostError::Failed(format!("couldn't start ssh: {error}")))?;
    let errors = Arc::new(Mutex::new(Vec::new()));
    if let Some(mut stderr) = child.stderr.take() {
        let errors = errors.clone();
        tokio::spawn(async move {
            let mut chunk = [0_u8; 4096];
            while let Ok(read) = stderr.read(&mut chunk).await {
                if read == 0 {
                    break;
                }
                let mut kept = errors.lock().unwrap_or_else(PoisonError::into_inner);
                kept.extend_from_slice(&chunk[..read]);
                let extra = kept.len().saturating_sub(KEPT_ERRORS);
                kept.drain(..extra);
            }
        });
    }
    let (Some(stdout), Some(stdin)) = (child.stdout.take(), child.stdin.take()) else {
        return Err(HostError::Failed("ssh gave no pipes".into()));
    };
    match HostClient::over(
        tokio::io::join(stdout, stdin),
        app_version,
        ClientKind::Bridge,
    )
    .await
    {
        Ok(client) => Ok(RemoteHost { client, child }),
        Err(HostError::Gone | HostError::Timeout) => {
            let _ = tokio::time::timeout(EXIT_WAIT, child.wait()).await;
            let _ = child.start_kill();
            let said =
                String::from_utf8_lossy(&errors.lock().unwrap_or_else(PoisonError::into_inner))
                    .trim()
                    .to_owned();
            Err(HostError::Failed(match explain(&said) {
                Some(hint) => hint.to_owned(),
                None if said.is_empty() => "the other device closed the connection".to_owned(),
                None => said,
            }))
        }
        Err(other) => Err(other),
    }
}

#[cfg(unix)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the SSH control socket's folder is the host's own"
)]
fn private_folder(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, PermissionsExt as _};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.uid() != unsafe { libc::geteuid() } {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} isn't a folder of this user's", path.display()),
        ));
    }
    if metadata.permissions().mode() & 0o077 != 0 {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;
