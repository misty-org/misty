use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use clap::{Args, Subcommand};
use serde_json::{json, Value};

pub const SOCKET_ENV: &str = "MISTY_HOST_API";
pub const TOKEN_ENV: &str = "MISTY_HOST_TOKEN";

#[derive(Debug, Args)]
pub struct Terminal {
    /// Path to host-api.sock (defaults to $MISTY_HOST_API, which Misty sets in its terminals).
    #[arg(long, global = true)]
    pub socket: Option<PathBuf>,
    /// Host API run token (defaults to $MISTY_HOST_TOKEN, which Misty sets in its terminals).
    #[arg(long, global = true)]
    pub token: Option<String>,
    #[command(subcommand)]
    pub command: TerminalCommand,
}

#[derive(Debug, Subcommand)]
pub enum TerminalCommand {
    /// List open terminals on the Misty host (including agent, state, and custom label).
    List,
    /// Print the host API JSON schema (methods, events, and OSC 7501 spec).
    Schema,
    /// Spawn a new terminal pane on the Misty host.
    Spawn {
        /// Optional terminal ID (auto-generated if omitted).
        #[arg(long)]
        id: Option<String>,
        /// Working directory for the terminal (defaults to current directory).
        #[arg(long)]
        folder: Option<PathBuf>,
        /// Terminal columns.
        #[arg(long, default_value_t = 100)]
        cols: u16,
        /// Terminal rows.
        #[arg(long, default_value_t = 30)]
        rows: u16,
        /// Optional initial command to run in the spawned terminal.
        #[arg(long)]
        command: Option<String>,
    },
    /// Split an existing terminal into a new pane in the same working directory.
    Split {
        /// Parent terminal ID.
        id: String,
        /// Split direction (horizontal or vertical).
        #[arg(long, default_value = "horizontal")]
        direction: String,
        /// Optional initial command to run in the new pane.
        #[arg(long)]
        command: Option<String>,
    },
    /// Send text / prompt input to a terminal pane.
    Prompt {
        /// Terminal ID.
        id: String,
        /// Text to write to the terminal.
        text: String,
        /// Do not append a trailing newline.
        #[arg(long)]
        no_submit: bool,
    },
    /// Read recent text output from a terminal pane.
    Read {
        /// Terminal ID.
        id: String,
        /// Number of trailing lines to read.
        #[arg(long, default_value_t = 100)]
        lines: usize,
    },
    /// Wait for a terminal pane to match a pattern, reach an agent state, or exit.
    Wait {
        /// Terminal ID.
        id: String,
        /// Optional substring to wait for in the terminal text.
        #[arg(long)]
        pattern: Option<String>,
        /// Optional agent state predicate to wait for (idle, working, blocked, done).
        #[arg(long)]
        state: Option<String>,
        /// Number of trailing lines to inspect.
        #[arg(long, default_value_t = 100)]
        lines: usize,
        /// Maximum time to wait in milliseconds.
        #[arg(long, default_value_t = 30_000)]
        timeout_ms: u64,
    },
    /// Resize a terminal pane.
    Resize {
        /// Terminal ID.
        id: String,
        /// Target columns.
        cols: u16,
        /// Target rows.
        rows: u16,
    },
    /// Close a terminal pane.
    Close {
        /// Terminal ID.
        id: String,
    },
    /// Set or clear a host-synced custom status label on a terminal pane.
    Label {
        /// Terminal ID.
        id: String,
        /// Custom status label (omit or pass empty string to clear).
        label: Option<String>,
    },
    /// Trigger one-click resume for a terminal's recorded agent session.
    Resume {
        /// Terminal ID.
        id: String,
    },
    /// Report program/agent status for a terminal (OSC 7501 RPC equivalent).
    Status {
        /// Terminal ID.
        id: String,
        /// State to report (idle, working, blocked, done, clear).
        state: String,
        /// Optional agent identifier (e.g. claude, codex, opencode).
        #[arg(long)]
        agent: Option<String>,
    },
    /// Subscribe to live host and terminal events over JSON-lines.
    Subscribe {
        /// Optional terminal ID filter.
        #[arg(long)]
        terminal_id: Option<String>,
        /// Omit raw terminal.output chunks and stream only state/lifecycle events.
        #[arg(long)]
        no_output: bool,
    },
}

fn resolve_socket_and_token(
    explicit_socket: Option<PathBuf>,
    explicit_token: Option<String>,
) -> Result<(PathBuf, String)> {
    let socket = explicit_socket
        .or_else(|| std::env::var_os(SOCKET_ENV).map(PathBuf::from))
        .filter(|socket| !socket.as_os_str().is_empty())
        .ok_or_else(|| {
            anyhow!("no host API socket: run this in a Misty terminal, pass --socket or set {SOCKET_ENV}")
        })?;
    let token = explicit_token
        .or_else(|| std::env::var(TOKEN_ENV).ok())
        .filter(|token| !token.is_empty())
        .ok_or_else(|| {
            anyhow!(
                "no host API token: run this in a Misty terminal, pass --token or set {TOKEN_ENV}"
            )
        })?;
    Ok((socket, token))
}

pub fn build_request(command: &TerminalCommand) -> Result<(&'static str, Value)> {
    match command {
        TerminalCommand::List => Ok(("terminal.list", json!({}))),
        TerminalCommand::Schema => Ok(("schema", json!({}))),
        TerminalCommand::Spawn {
            id,
            folder,
            cols,
            rows,
            command,
        } => {
            let folder = match folder {
                Some(path) => path.clone(),
                None => std::env::current_dir().context("couldn't determine current directory")?,
            };
            let mut params = json!({
                "folder": folder.to_string_lossy(),
                "cols": cols,
                "rows": rows,
            });
            if let Some(id) = id {
                params["id"] = json!(id);
            }
            if let Some(cmd) = command {
                params["command"] = json!(cmd);
            }
            Ok(("terminal.spawn", params))
        }
        TerminalCommand::Split {
            id,
            direction,
            command,
        } => {
            let mut params = json!({
                "id": id,
                "direction": direction,
            });
            if let Some(cmd) = command {
                params["command"] = json!(cmd);
            }
            Ok(("terminal.split", params))
        }
        TerminalCommand::Prompt {
            id,
            text,
            no_submit,
        } => Ok((
            "terminal.prompt",
            json!({
                "id": id,
                "text": text,
                "submit": !no_submit,
            }),
        )),
        TerminalCommand::Read { id, lines } => Ok((
            "terminal.read",
            json!({
                "id": id,
                "lines": lines,
            }),
        )),
        TerminalCommand::Wait {
            id,
            pattern,
            state,
            lines,
            timeout_ms,
        } => {
            let mut params = json!({
                "id": id,
                "lines": lines,
                "timeout_ms": timeout_ms,
            });
            if let Some(pattern) = pattern {
                params["pattern"] = json!(pattern);
            }
            if let Some(state) = state {
                params["state"] = json!(state);
            }
            Ok(("terminal.wait", params))
        }
        TerminalCommand::Resize { id, cols, rows } => Ok((
            "terminal.resize",
            json!({
                "id": id,
                "cols": cols,
                "rows": rows,
            }),
        )),
        TerminalCommand::Close { id } => Ok(("terminal.close", json!({ "id": id }))),
        TerminalCommand::Label { id, label } => {
            let mut params = json!({ "id": id });
            if let Some(label) = label.as_deref().filter(|l| !l.trim().is_empty()) {
                params["label"] = json!(label);
            }
            Ok(("terminal.label", params))
        }
        TerminalCommand::Resume { id } => Ok(("terminal.resume", json!({ "id": id }))),
        TerminalCommand::Status { id, state, agent } => {
            let mut params = json!({
                "id": id,
                "state": state,
            });
            if let Some(agent) = agent {
                params["agent"] = json!(agent);
            }
            Ok(("status.report", params))
        }
        TerminalCommand::Subscribe {
            terminal_id,
            no_output,
        } => {
            let mut params = json!({
                "include_output": !no_output,
            });
            if let Some(id) = terminal_id {
                params["terminal_id"] = json!(id);
            }
            Ok(("events.subscribe", params))
        }
    }
}

#[cfg(unix)]
pub fn call_socket<W: Write>(
    socket: &Path,
    token: &str,
    method: &str,
    params: Value,
    out: &mut W,
) -> Result<()> {
    use std::os::unix::net::UnixStream;
    let mut stream = UnixStream::connect(socket)
        .with_context(|| format!("couldn't connect to host API socket {}", socket.display()))?;
    let request = json!({
        "id": 1,
        "token": token,
        "method": method,
        "params": params,
    });
    writeln!(stream, "{request}")?;
    stream.flush()?;

    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let line = line.context("error reading from host API socket")?;
        if line.trim().is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(&line)
            .with_context(|| format!("invalid JSON from host API: {line}"))?;
        if let Some(error) = value.get("error") {
            let code = error["code"].as_str().unwrap_or("error");
            let message = error["message"].as_str().unwrap_or("host refused request");
            return Err(anyhow!("{code}: {message}"));
        }
        if let Some(result) = value.get("result") {
            writeln!(out, "{}", serde_json::to_string_pretty(result)?)?;
            out.flush()?;
            if method != "events.subscribe" {
                return Ok(());
            }
        } else if value.get("event").is_some() {
            writeln!(out, "{line}")?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(not(unix))]
pub fn call_socket<W: Write>(
    _socket: &Path,
    _token: &str,
    _method: &str,
    _params: Value,
    _out: &mut W,
) -> Result<()> {
    anyhow::bail!("host-api.sock terminal client is only supported on Unix")
}

pub fn run(options: Terminal) -> Result<()> {
    let (socket, token) = resolve_socket_and_token(options.socket, options.token)?;
    let (method, params) = build_request(&options.command)?;
    let mut stdout = std::io::stdout().lock();
    call_socket(&socket, &token, method, params, &mut stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_expected_json_rpc_requests() {
        let (method, params) = build_request(&TerminalCommand::List).unwrap();
        assert_eq!(method, "terminal.list");
        assert_eq!(params, json!({}));

        let (method, params) = build_request(&TerminalCommand::Schema).unwrap();
        assert_eq!(method, "schema");
        assert_eq!(params, json!({}));

        let (method, params) = build_request(&TerminalCommand::Prompt {
            id: "t-1".into(),
            text: "echo hi".into(),
            no_submit: false,
        })
        .unwrap();
        assert_eq!(method, "terminal.prompt");
        assert_eq!(
            params,
            json!({ "id": "t-1", "text": "echo hi", "submit": true })
        );

        let (method, params) = build_request(&TerminalCommand::Wait {
            id: "t-1".into(),
            pattern: Some("READY".into()),
            state: Some("blocked".into()),
            lines: 50,
            timeout_ms: 5000,
        })
        .unwrap();
        assert_eq!(method, "terminal.wait");
        assert_eq!(
            params,
            json!({
                "id": "t-1",
                "pattern": "READY",
                "state": "blocked",
                "lines": 50,
                "timeout_ms": 5000
            })
        );

        let (method, params) = build_request(&TerminalCommand::Status {
            id: "t-1".into(),
            state: "working".into(),
            agent: Some("claude".into()),
        })
        .unwrap();
        assert_eq!(method, "status.report");
        assert_eq!(
            params,
            json!({ "id": "t-1", "state": "working", "agent": "claude" })
        );
    }

    #[cfg(unix)]
    #[test]
    fn talks_json_lines_over_unix_socket() {
        use std::os::unix::net::UnixListener;

        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("host-api.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(req["token"], "tok-1");
            assert_eq!(req["method"], "terminal.read");
            assert_eq!(req["params"]["id"], "t-9");
            writeln!(
                stream,
                "{}",
                json!({ "id": req["id"], "result": { "id": "t-9", "text": "hello world" } })
            )
            .unwrap();
        });

        let mut out = Vec::new();
        call_socket(
            &sock,
            "tok-1",
            "terminal.read",
            json!({ "id": "t-9", "lines": 20 }),
            &mut out,
        )
        .unwrap();
        server.join().unwrap();

        let printed: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(printed["id"], "t-9");
        assert_eq!(printed["text"], "hello world");
    }
}
