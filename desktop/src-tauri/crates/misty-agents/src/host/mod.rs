#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "decides which folders are open from their real paths and the owner's own settings"
)]
mod agent_models;
mod agent_runs;
pub mod api;
mod app_calls;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "automations persists offline automation edits in the host's session folder"
)]
pub mod automations;
mod bot_asks;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_card verifies signed Bot cards and updates SQLite watermarks in the host's data store"
)]
pub mod bot_card;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_change inspects and pushes isolated per-job clean copies under the host's session directory"
)]
mod bot_change;
pub mod bot_exchanges;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "finds out where a chat's own folders really are, to compare them with the one it asked for"
)]
mod bot_helpers;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_jobs creates and sweeps isolated per-job scratch folders under the host's session directory"
)]
pub mod bot_jobs;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_machine keeps the Bots' own computers in Misty's folder and finds the programs that came with Misty"
)]
mod bot_machine;
mod bot_powers;
mod bot_proof;
mod bot_screen;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_turns keeps pending Bot turns inside the host's own session folder"
)]
mod bot_turns;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bot_worker persists durable delegation and legacy folder state in the host's session folder"
)]
mod bot_worker;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "asks whether a chat's folder is still there"
)]
mod chat_turns;
mod clients;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "code_work prepares isolated local git clones and runs locked commands inside per-job scratch directories"
)]
pub mod code_work;
mod computer;
mod cron;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "device_trust stores sealed device trust state and SQLite revocation blocklist in the host's session folder"
)]
pub mod device_trust;
mod engines;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "environment.toml lives in ~/.misty/environment.toml on the host"
)]
pub mod environment;
mod forge_cli;
mod git;
#[cfg(unix)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a handoff moves the host's own files and sockets in its session folder"
)]
mod handoff_flow;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "copies between the folders of one job, in the host's own session folder"
)]
mod job_copy;
mod job_lease;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the run journal lives in the host's own session folder (runs/<run>)"
)]
mod journal;
mod mcp_call;
mod mcp_proxy;
#[cfg_attr(
    test,
    allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "tests build their fixtures in their own temporary folders"
    )
)]
pub mod mcp_server;
mod memory_brief;
mod notify;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "finds out where a run's own folders really are; what is in them opens through the files gate"
)]
mod open_files;
mod outbox;
#[allow(
    clippy::disallowed_methods,
    reason = "the host resolves its own program and the folder Misty's programs run from"
)]
mod peer;
pub(crate) mod permission_docs;
mod processes;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "tests build their fixtures in their own temporary folders"
)]
mod project_bridge;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "project_folders canonicalizes and checks the owner's configured authorized roots"
)]
mod project_folders;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "provider_probe inspects local CLI installation and read-only auth state on the host"
)]
pub mod provider_probe;
mod realtime;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "remote control keeps its audit log and pinned keys in the host's own session folder and reads authorized agent folders"
)]
mod remote_control;
mod run_family;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a run's PATH shim and the runs it lists are the host's own files in its session folder"
)]
mod runs;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the host's lock, socket and host.json are its own files in its session folder"
)]
mod server;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "settings persists host settings.json in the host's own session folder"
)]
mod settings;
pub mod shells;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the owner's commands keep this computer's record and allowed folders in ~/.misty"
)]
mod sign_in;
#[cfg_attr(
    test,
    allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "tests build their fixtures in their own temporary folders"
    )
)]
mod ssh_projects;
pub(crate) mod terminal;
mod terminals;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "wakes persists durable wake events, family stops, and parent links in the host's SQLite store"
)]
pub mod wakes;

#[cfg(test)]
mod stand_in_app;

/// Tests keep what Misty writes out of the person's own data. The home folder stays, since tests of the lock check
/// that it is closed.
#[cfg(test)]
#[ctor::ctor]
fn isolate_tests() {
    misty_core::files::paths::isolate_data_for_tests();
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "tests build their fixtures in their own temporary folders"
)]
mod tests;

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "proving job tests build practice git repos and check real OS command lock containment"
)]
mod proving_jobs_tests;

use std::ffi::OsString;

use misty_core::protocol::{SessionPaths, StopRuns};

use crate::host::terminal::shutdown::ShutdownReason;

pub const USAGE: &str = "misty-agents host --session <name> --channel <channel>, or host stop|status|bridge --session <name> --channel <channel>";

const OK: i32 = 0;
const FAILED: i32 = 1;
const USAGE_ERROR: i32 = 2;
/// The Linux service doesn't start the host again after this.
const SIGNED_OUT: i32 = 3;

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    Serve,
    Stop(StopRuns),
    Status,
    Bridge,
    HandoffImport(String, String),
}

#[derive(Debug, PartialEq, Eq)]
struct Command {
    mode: Mode,
    session: String,
    channel: String,
}

fn texts(args: &[OsString]) -> Result<Vec<String>, String> {
    args.iter()
        .map(|arg| {
            arg.to_str()
                .map(str::to_owned)
                .ok_or_else(|| "arguments must be text".to_owned())
        })
        .collect()
}

fn parse(args: &[String]) -> Result<Command, String> {
    let mut rest = args;
    let mut mode = Mode::Serve;
    match rest.first().map(String::as_str) {
        Some("stop") => {
            mode = Mode::Stop(StopRuns::End);
            rest = &rest[1..];
        }
        Some("status") => {
            mode = Mode::Status;
            rest = &rest[1..];
        }
        Some("bridge") => {
            mode = Mode::Bridge;
            rest = &rest[1..];
        }
        Some("--handoff-import") => {
            let (Some(socket), Some(token), None) = (rest.get(1), rest.get(2), rest.get(3)) else {
                return Err("--handoff-import takes a socket and a token".into());
            };
            return Ok(Command {
                mode: Mode::HandoffImport(socket.clone(), token.clone()),
                session: String::new(),
                channel: String::new(),
            });
        }
        _ => {}
    }
    let mut session = None;
    let mut channel = None;
    let mut index = 0;
    while index < rest.len() {
        let value = rest.get(index + 1).cloned();
        match rest[index].as_str() {
            "--session" => session = Some(value.ok_or("missing value for --session")?),
            "--channel" => channel = Some(value.ok_or("missing value for --channel")?),
            "--keep-runs" if matches!(mode, Mode::Stop(_)) => {
                mode = Mode::Stop(StopRuns::Keep);
                index += 1;
                continue;
            }
            other => return Err(format!("unknown argument {other}")),
        }
        index += 2;
    }
    let session = session.ok_or("missing --session")?;
    let channel = channel.ok_or("missing --channel")?;
    misty_core::protocol::paths::validate_name(&session)?;
    misty_core::protocol::paths::validate_name(&channel)
        .map_err(|error| error.replacen("session", "channel", 1))?;
    Ok(Command {
        mode,
        session,
        channel,
    })
}

pub fn run(args: &[OsString]) -> i32 {
    let args = match texts(args) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("misty-agents host: {error}");
            return USAGE_ERROR;
        }
    };
    match sign_in::ssh::read(&args) {
        Some(Ok(order)) => return sign_in::ssh::run(order),
        Some(Err(error)) => {
            eprintln!("misty-agents host: {error}\nusage: {}", sign_in::ssh::USAGE);
            return USAGE_ERROR;
        }
        None => {}
    }
    match sign_in::read(&args) {
        Some(Ok(order)) => return sign_in::run(order),
        Some(Err(error)) => {
            eprintln!("misty-agents host: {error}\nusage: {}", sign_in::USAGE);
            return USAGE_ERROR;
        }
        None => {}
    }
    let command = match parse(&args) {
        Ok(command) => command,
        Err(error) => {
            eprintln!(
                "misty-agents host: {error}\nusage: {USAGE}\n   or: {}",
                sign_in::USAGE
            );
            return USAGE_ERROR;
        }
    };
    if let Mode::HandoffImport(socket, token) = &command.mode {
        return import(std::path::Path::new(socket), token);
    }
    let paths = match SessionPaths::locate(&command.channel, &command.session) {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("misty-agents host: {error}");
            return FAILED;
        }
    };
    match command.mode {
        Mode::Serve => serve(paths),
        Mode::Stop(runs) => match crate::host::terminal::session::stop_session(&paths, runs) {
            Ok(_) => OK,
            Err(error) => {
                eprintln!("misty-agents host: {error}");
                FAILED
            }
        },
        Mode::Status => {
            let info = crate::host::terminal::session::session_info(&paths);
            println!(
                "{}",
                serde_json::to_string_pretty(&info).unwrap_or_default()
            );
            if info.running {
                OK
            } else {
                FAILED
            }
        }
        Mode::Bridge => bridge(&paths),
        Mode::HandoffImport(..) => USAGE_ERROR,
    }
}

#[cfg(unix)]
fn import(socket: &std::path::Path, token: &str) -> i32 {
    crate::host::terminal::platform::raise_server_nofile_limit();
    let (imported, _stream) = match handoff_flow::receive(socket, token) {
        Ok(received) => received,
        Err(error) => {
            eprintln!("misty-agents host: couldn't take over: {error}");
            return FAILED;
        }
    };
    let paths = match SessionPaths::locate(&imported.manifest.channel, &imported.manifest.session) {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("misty-agents host: {error}");
            return FAILED;
        }
    };
    serve_with(paths, Some(imported))
}

#[cfg(not(unix))]
fn import(_socket: &std::path::Path, _token: &str) -> i32 {
    eprintln!("misty-agents host: live handoff is only on macOS");
    USAGE_ERROR
}

#[cfg(unix)]
fn bridge(paths: &SessionPaths) -> i32 {
    let stream = match crate::host::terminal::ipc::connect_local_stream(&paths.client_socket) {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("misty-agents host: the host isn't running: {error}");
            return FAILED;
        }
    };
    match crate::host::terminal::platform::forward_remote_bridge_stdio(stream, false) {
        Ok(()) => OK,
        Err(error) => {
            eprintln!("misty-agents host: the bridge stopped: {error}");
            FAILED
        }
    }
}

#[cfg(not(unix))]
fn bridge(_paths: &SessionPaths) -> i32 {
    eprintln!("misty-agents host: the bridge is only on macOS");
    FAILED
}

#[cfg(unix)]
type Carried = Option<handoff_flow::Imported>;
#[cfg(not(unix))]
type Carried = Option<()>;

fn serve(paths: SessionPaths) -> i32 {
    serve_with(paths, None)
}

fn serve_with(paths: SessionPaths, carried: Carried) -> i32 {
    crate::host::terminal::platform::raise_server_nofile_limit();
    #[cfg(target_os = "macos")]
    let _ = crate::host::terminal::platform::prepare_server_process(carried.is_some());
    crate::host::terminal::session::set_active(paths.clone());
    let policy = match peer::PeerPolicy::for_this_program() {
        Ok(policy) => policy,
        Err(error) => {
            eprintln!("misty-agents host: {error}");
            return FAILED;
        }
    };
    #[cfg(unix)]
    let keep = carried
        .as_ref()
        .map(handoff_flow::Imported::carried)
        .unwrap_or_default();
    #[cfg(not(unix))]
    let keep = std::collections::HashSet::new();
    let (host, listener, _lock) = match server::start_with(paths, policy, &keep, carried.is_some())
    {
        Ok(server::Start::Serving(host, listener, lock)) => (host, listener, lock),
        Ok(server::Start::AlreadyRunning) => return OK,
        Err(error) => {
            eprintln!("misty-agents host: couldn't start: {error}");
            return FAILED;
        }
    };
    crate::host::terminal::logging::init_file_logging(misty_core::protocol::paths::LOG_FILE);
    crate::host::terminal::logging::startup("host");
    #[cfg(unix)]
    if let Some(imported) = carried {
        handoff_flow::adopt(&host, imported);
    }
    {
        let signalled = host.clone();
        host.runtime().block_on(async move {
            let host = signalled;
            crate::host::terminal::platform::spawn_server_signal_monitor(move |signal| {
                host.request_stop(ShutdownReason::Signal(signal));
            });
        });
    }
    let serving = host.clone();
    let served = std::thread::Builder::new()
        .name("misty-host-accept".into())
        .spawn(move || serving.serve(listener));
    match served {
        Ok(handle) => {
            let _ = handle.join();
        }
        Err(error) => {
            tracing::error!(%error, "couldn't start the host's accept loop");
            return FAILED;
        }
    }
    crate::host::terminal::logging::shutdown("host");
    OK
}

#[cfg(test)]
mod parse_tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn serving_needs_a_session_and_a_channel() {
        assert_eq!(
            parse(&args(&["--session", "a-1", "--channel", "rel"])),
            Ok(Command {
                mode: Mode::Serve,
                session: "a-1".into(),
                channel: "rel".into()
            })
        );
        assert!(parse(&args(&["--session", "a-1"])).is_err());
        assert!(parse(&args(&["--session", "../a", "--channel", "rel"])).is_err());
        assert!(parse(&args(&["--session", "a-1", "--channel", "a/b"])).is_err());
        assert!(parse(&args(&["--bogus"])).is_err());
    }

    #[test]
    fn stop_status_and_bridge_are_subcommands() {
        assert_eq!(
            parse(&args(&[
                "stop",
                "--session",
                "a-1",
                "--channel",
                "rel",
                "--keep-runs"
            ]))
            .unwrap()
            .mode,
            Mode::Stop(StopRuns::Keep)
        );
        assert_eq!(
            parse(&args(&["stop", "--session", "a-1", "--channel", "rel"]))
                .unwrap()
                .mode,
            Mode::Stop(StopRuns::End)
        );
        assert_eq!(
            parse(&args(&[
                "status",
                "--session",
                "a-1",
                "--channel",
                "dev-default"
            ]))
            .unwrap()
            .mode,
            Mode::Status
        );
        assert_eq!(
            parse(&args(&["bridge", "--session", "a-1", "--channel", "rel"]))
                .unwrap()
                .mode,
            Mode::Bridge
        );
    }
}
