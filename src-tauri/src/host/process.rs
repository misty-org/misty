use std::io;
use std::pin::Pin;
use std::process::ExitStatus;
use std::task::{Context, Poll};

use protocol::process::{HostChild, HostOutput, HostStdin};
use protocol::CommandSpec;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

pub struct Spawn<'a> {
    pub run_id: &'a str,
    pub stdin: bool,
    pub kill_on_drop: bool,
}

enum Inner {
    Local(tokio::process::Child),
    Host(HostChild),
}

pub struct Child {
    inner: Inner,
    pub stdin: Option<ChildStdin>,
    pub stdout: Option<ChildStdout>,
    pub stderr: Option<ChildStderr>,
}

impl From<tokio::process::Child> for Child {
    fn from(mut child: tokio::process::Child) -> Self {
        Self {
            stdin: child.stdin.take().map(ChildStdin::Local),
            stdout: child.stdout.take().map(ChildOutput::Stdout),
            stderr: child.stderr.take().map(ChildOutput::Stderr),
            inner: Inner::Local(child),
        }
    }
}

impl From<HostChild> for Child {
    fn from(mut child: HostChild) -> Self {
        Self {
            stdin: child.stdin.take().map(ChildStdin::Host),
            stdout: child.stdout.take().map(ChildOutput::Host),
            stderr: child.stderr.take().map(ChildOutput::Host),
            inner: Inner::Host(child),
        }
    }
}

impl Child {
    pub fn id(&self) -> Option<u32> {
        match &self.inner {
            Inner::Local(child) => child.id(),
            Inner::Host(child) => child.id(),
        }
    }

    pub fn start_kill(&mut self) -> io::Result<()> {
        match &mut self.inner {
            Inner::Local(child) => child.start_kill(),
            Inner::Host(child) => child.start_kill(),
        }
    }

    pub async fn kill(&mut self) -> io::Result<()> {
        match &mut self.inner {
            Inner::Local(child) => child.kill().await,
            Inner::Host(child) => child.kill().await,
        }
    }

    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        match &mut self.inner {
            Inner::Local(child) => child.wait().await,
            Inner::Host(child) => child.wait().await,
        }
    }

    #[cfg(test)]
    pub async fn wait_with_output(mut self) -> io::Result<std::process::Output> {
        use tokio::io::AsyncReadExt;
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let (mut out, mut err) = (self.stdout.take(), self.stderr.take());
        let reading = async {
            if let Some(out) = out.as_mut() {
                out.read_to_end(&mut stdout).await?;
            }
            if let Some(err) = err.as_mut() {
                err.read_to_end(&mut stderr).await?;
            }
            Ok::<(), io::Error>(())
        };
        reading.await?;
        let status = self.wait().await?;
        Ok(std::process::Output {
            status,
            stdout,
            stderr,
        })
    }

    #[cfg(windows)]
    pub fn local(&self) -> Option<&tokio::process::Child> {
        match &self.inner {
            Inner::Local(child) => Some(child),
            Inner::Host(_) => None,
        }
    }
}

pub enum ChildStdin {
    Local(tokio::process::ChildStdin),
    Host(HostStdin),
}

impl From<tokio::process::ChildStdin> for ChildStdin {
    fn from(stdin: tokio::process::ChildStdin) -> Self {
        Self::Local(stdin)
    }
}

impl AsyncWrite for ChildStdin {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Self::Local(stdin) => Pin::new(stdin).poll_write(cx, buf),
            Self::Host(stdin) => Pin::new(stdin).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Local(stdin) => Pin::new(stdin).poll_flush(cx),
            Self::Host(stdin) => Pin::new(stdin).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Local(stdin) => Pin::new(stdin).poll_shutdown(cx),
            Self::Host(stdin) => Pin::new(stdin).poll_shutdown(cx),
        }
    }
}

pub enum ChildOutput {
    Stdout(tokio::process::ChildStdout),
    Stderr(tokio::process::ChildStderr),
    Host(HostOutput),
}

pub type ChildStdout = ChildOutput;
pub type ChildStderr = ChildOutput;

impl From<tokio::process::ChildStdout> for ChildOutput {
    fn from(stdout: tokio::process::ChildStdout) -> Self {
        Self::Stdout(stdout)
    }
}

impl From<tokio::process::ChildStderr> for ChildOutput {
    fn from(stderr: tokio::process::ChildStderr) -> Self {
        Self::Stderr(stderr)
    }
}

impl AsyncRead for ChildOutput {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Stdout(out) => Pin::new(out).poll_read(cx, buf),
            Self::Stderr(out) => Pin::new(out).poll_read(cx, buf),
            Self::Host(out) => Pin::new(out).poll_read(cx, buf),
        }
    }
}

fn text(value: &std::ffi::OsStr, what: &str) -> io::Result<String> {
    value.to_str().map(str::to_owned).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the {what} of an engine's command isn't text"),
        )
    })
}

pub(crate) fn is_blocked_inherited_env(key: &str) -> bool {
    if matches!(key, "CARGO_HOME" | "RUSTUP_HOME") {
        return false;
    }
    matches!(
        key,
        "CLAUDECODE"
            | "CLAUDE_PID"
            | "CLAUDE_EFFORT"
            | "AI_AGENT"
            | "CARGO"
            | "RUSTC"
            | "RUSTDOC"
            | "OUT_DIR"
            | "BAGGAGE"
    ) || key.starts_with("CLAUDE_CODE_")
        || key.starts_with("CLAUDE_PREVIEW_")
        || key.starts_with("CARGO_")
        || key.starts_with("RUSTC_")
        || key.starts_with("TAURI_")
        || key.starts_with("MISTY_DESKTOP_DEV_")
        || key.starts_with("MISTY_DEV_")
        || key.starts_with("SENTRY_")
}

pub fn spec_of(command: &tokio::process::Command) -> io::Result<CommandSpec> {
    let command = command.as_std();
    let mut env: Vec<(String, Option<String>)> = std::env::vars_os()
        .filter_map(|(name, value)| {
            let name = name.into_string().ok()?;
            if is_blocked_inherited_env(&name) {
                return None;
            }
            Some((name, value.into_string().ok()))
        })
        .collect();
    for (name, value) in command.get_envs() {
        let name = text(name, "environment")?;
        let value = value.map(|value| text(value, "environment")).transpose()?;
        env.retain(|(have, _)| have != &name);
        env.push((name, value));
    }
    env.retain(|(_, value)| value.is_some());
    Ok(CommandSpec {
        program: text(command.get_program(), "program")?,
        args: command
            .get_args()
            .map(|arg| text(arg, "arguments"))
            .collect::<io::Result<_>>()?,
        env,
        cwd: command
            .get_current_dir()
            .map(std::path::Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok()),
        process_group: true,
        windows_hide_console: true,
        windows_kill_on_close: true,
    })
}

pub fn place_of(body: &serde_json::Value) -> (String, Option<protocol::ThreadRef>) {
    let text = |value: &serde_json::Value| {
        value
            .as_str()
            .filter(|id| !id.is_empty() && id.len() <= 128)
            .map(str::to_owned)
    };
    let account = text(&body["account"]).unwrap_or_default();
    let thread = match (
        text(&body["agent_memory"]["space_id"]),
        text(&body["agent_memory"]["conversation_id"]),
        text(&body["conversation_id"]),
    ) {
        (Some(space), Some(channel), Some(thread)) => Some(protocol::ThreadRef {
            space,
            channel,
            thread,
        }),
        _ => None,
    };
    (account, thread)
}

pub fn grants_of(
    folder: Option<std::path::PathBuf>,
    lent: Vec<crate::agents::file_grants::Grant>,
) -> Vec<(std::path::PathBuf, bool)> {
    folder
        .into_iter()
        .map(|folder| (folder, true))
        .chain(
            lent.into_iter()
                .filter(|grant| grant.live())
                .map(|grant| (grant.root, grant.caps.writes())),
        )
        .collect()
}

#[cfg(test)]
pub(crate) fn run_grants(
    _run_id: &str,
    _body: Option<&serde_json::Value>,
) -> Vec<(std::path::PathBuf, bool)> {
    Vec::new()
}

#[cfg(not(test))]
pub(crate) fn run_grants(
    run_id: &str,
    body: Option<&serde_json::Value>,
) -> Vec<(std::path::PathBuf, bool)> {
    let lent = body
        .and_then(|body| body["agent_id"].as_str())
        .filter(|agent| !agent.is_empty())
        .and_then(|agent| {
            let app = crate::engines::runs::app()?;
            crate::agents::file_grants::live_for(&app, agent).ok()
        })
        .unwrap_or_default();
    grants_of(crate::engines::runs::folder_of(run_id), lent)
}

pub fn notes_of(body: &serde_json::Value) -> Vec<protocol::RunNote> {
    let mut notes = Vec::new();
    if let Some(engine) = body["engine"]["id"].as_str().filter(|id| !id.is_empty()) {
        notes.push(protocol::RunNote::Engine(engine.to_owned()));
    }
    if let Some(agent) = body["agent"]["name"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
    {
        notes.push(protocol::RunNote::Agent(
            agent.trim().chars().take(80).collect(),
        ));
    }
    notes.push(protocol::RunNote::Request(body.to_string()));
    notes
}

#[cfg(not(test))]
pub async fn spawn(command: &mut tokio::process::Command, spawn: Spawn<'_>) -> io::Result<Child> {
    let hub = super::current().map_err(io::Error::other)?;
    let body = crate::engines::runs::request_of(spawn.run_id);
    let (account, thread) = body.as_ref().map(place_of).unwrap_or_default();
    let grants = run_grants(spawn.run_id, body.as_ref());
    let request = protocol::process::SpawnRequest {
        run_id: spawn.run_id.to_owned(),
        account,
        thread,
        spec: spec_of(command)?,
        stdin: if spawn.stdin {
            protocol::StdinMode::Piped
        } else {
            protocol::StdinMode::Null
        },
        kill_on_drop: spawn.kill_on_drop,
        grants,
    };
    let child = hub.spawn(request).await;
    if child.is_ok() {
        if let Some(body) = body {
            for note in notes_of(&body) {
                super::note_run(spawn.run_id, note);
            }
        }
    }
    child.map(Child::from).map_err(|error| match error {
        protocol::HostError::NotFound(why) => io::Error::new(io::ErrorKind::NotFound, why),
        other => io::Error::other(super::failed(other)),
    })
}

#[cfg(test)]
pub async fn spawn(command: &mut tokio::process::Command, _spawn: Spawn<'_>) -> io::Result<Child> {
    command.spawn().map(Child::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_may_reach_its_own_folder_and_the_folders_lent_to_its_agent() {
        use crate::agents::file_grants::{Caps, Grant};
        let grant = |root: &str, caps, revoked_at| Grant {
            id: root.into(),
            agent_id: "agent-1".into(),
            root: root.into(),
            caps,
            label: String::new(),
            created_at: 0,
            revoked_at,
        };
        let grants = grants_of(
            Some("/chats/t1".into()),
            vec![
                grant("/Users/me/site", Caps::ReadWrite, None),
                grant("/Users/me/notes", Caps::Read, None),
                grant("/Users/me/old", Caps::ReadWrite, Some(5)),
            ],
        );
        assert_eq!(
            grants,
            [
                ("/chats/t1".into(), true),
                ("/Users/me/site".into(), true),
                ("/Users/me/notes".into(), false),
            ]
        );
        assert!(grants_of(None, Vec::new()).is_empty());
    }

    #[test]
    fn a_command_becomes_a_spec_with_the_apps_environment_and_its_changes() {
        let mut command = tokio::process::Command::new("claude");
        command
            .args(["-p", "--output-format", "stream-json"])
            .env("MISTY_SPEC_TEST", "yes")
            .env_remove("HOME")
            .current_dir("/tmp");
        let spec = spec_of(&command).unwrap();
        assert_eq!(spec.program, "claude");
        assert_eq!(spec.args, ["-p", "--output-format", "stream-json"]);
        assert_eq!(spec.cwd.as_deref(), Some(std::path::Path::new("/tmp")));
        let value = |name: &str| {
            spec.env
                .iter()
                .find(|(have, _)| have == name)
                .and_then(|(_, value)| value.clone())
        };
        assert_eq!(value("MISTY_SPEC_TEST").as_deref(), Some("yes"));
        assert_eq!(value("HOME"), None);
        assert!(spec.process_group);
    }

    #[test]
    fn inherited_env_filter_strips_nested_session_and_dev_vars_while_allowing_explicit_overrides() {
        for blocked in [
            "CLAUDECODE",
            "CLAUDE_CODE_ENTRYPOINT",
            "CLAUDE_PID",
            "CARGO_MANIFEST_DIR",
            "TAURI_ENV_DEBUG",
            "MISTY_DEV_MODE",
            "SENTRY_DSN",
        ] {
            assert!(is_blocked_inherited_env(blocked), "expected {blocked} to be blocked");
        }
        for allowed in [
            "CARGO_HOME",
            "RUSTUP_HOME",
            "CLAUDE_CONFIG_DIR",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ANTHROPIC_API_KEY",
        ] {
            assert!(!is_blocked_inherited_env(allowed), "expected {allowed} to be allowed");
        }
        let mut command = tokio::process::Command::new("claude");
        command.env("CLAUDE_CODE_EFFORT_LEVEL", "low");
        let spec = spec_of(&command).unwrap();
        let effort = spec
            .env
            .iter()
            .find(|(have, _)| have == "CLAUDE_CODE_EFFORT_LEVEL")
            .and_then(|(_, value)| value.as_deref());
        assert_eq!(effort, Some("low"));
    }

    #[test]
    fn a_runs_thread_and_notes_come_from_its_request() {
        let body = serde_json::json!({
            "account": "acct",
            "conversation_id": "thread-1",
            "agent_memory": { "space_id": "space-1", "conversation_id": "channel-1" },
            "agent": { "name": " Scout " },
            "engine": { "id": "claude" },
        });
        let (account, thread) = place_of(&body);
        assert_eq!(account, "acct");
        assert_eq!(
            thread,
            Some(protocol::ThreadRef {
                space: "space-1".into(),
                channel: "channel-1".into(),
                thread: "thread-1".into(),
            })
        );
        let notes = notes_of(&body);
        assert_eq!(notes[0], protocol::RunNote::Engine("claude".into()));
        assert_eq!(notes[1], protocol::RunNote::Agent("Scout".into()));
        assert!(matches!(&notes[2], protocol::RunNote::Request(raw) if raw.contains("thread-1")));
        assert_eq!(place_of(&serde_json::json!({ "account": "a" })).1, None);
    }
}
