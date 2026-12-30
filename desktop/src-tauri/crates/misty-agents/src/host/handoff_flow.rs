use std::collections::HashSet;
use std::os::fd::{FromRawFd as _, IntoRawFd as _, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use misty_core::protocol::{HostError, SessionPaths, PROTOCOL_VERSION};
use serde::{Deserialize, Serialize};

use crate::host::runs::processes::ProcessRecord;
use crate::host::server::Host;
use crate::host::terminal::handoff::{
    accept_with_timeout, bind_listener, close_raw_fds, expect_line, read_line_unbuffered, recv_fds,
    send_fds, write_line, OWNED_ACK_TIMEOUT, READY_TIMEOUT,
};
use crate::host::terminals::TerminalRecord;

const HANDOFF_VERSION: u32 = 1;
const READERS_PAUSE: Duration = Duration::from_secs(2);

#[derive(Serialize, Deserialize)]
pub(crate) struct Manifest {
    pub version: u32,
    pub source_version: String,
    pub protocol: u32,
    pub channel: String,
    pub session: String,
    pub terminals: Vec<TerminalRecord>,
    pub processes: Vec<ProcessRecord>,
    #[serde(default)]
    pub tokens: Vec<(String, crate::host::runs::run_table::Scope)>,
}

impl Manifest {
    fn fd_count(&self) -> usize {
        self.terminals.len()
            + self
                .processes
                .iter()
                .map(|process| 2 + usize::from(process.stdin))
                .sum::<usize>()
    }
}

pub(crate) struct Imported {
    pub manifest: Manifest,
    pub fds: Vec<OwnedFd>,
}

impl Imported {
    pub(crate) fn carried(&self) -> HashSet<String> {
        self.manifest
            .processes
            .iter()
            .map(|process| process.key.clone())
            .collect()
    }
}

fn failed(error: impl std::fmt::Display) -> HostError {
    HostError::Failed(format!("the handoff failed: {error}"))
}

fn import_program(host: &Host, asked: Option<PathBuf>) -> Result<PathBuf, HostError> {
    let program = match asked {
        Some(program) => program,
        None => std::env::current_exe().map_err(failed)?,
    };
    let program = std::fs::canonicalize(&program)
        .map_err(|_| HostError::NotFound(format!("{} isn't there", program.display())))?;
    if program.parent() != Some(host.policy().folder.as_path()) {
        return Err(HostError::Denied(
            "a host only hands over to Misty's own program".into(),
        ));
    }
    Ok(program)
}

fn token() -> String {
    let mut bytes = [0_u8; 24];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn export(host: &Host, import_exe: Option<PathBuf>) -> Result<(), HostError> {
    let program = import_program(host, import_exe)?;
    let socket = host
        .paths()
        .client_socket
        .with_file_name(format!("handoff-{}.sock", std::process::id()));
    let listener = bind_listener(&socket).map_err(failed)?;
    let token = token();
    let mut command = std::process::Command::new(&program);
    command
        .arg("host")
        .arg("--handoff-import")
        .arg(&socket)
        .arg(&token)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    crate::host::terminal::platform::detach_server_daemon_command(&mut command);
    let mut child = command.spawn().map_err(failed)?;
    let handed = hand_over(host, &listener, &token);
    let _ = std::fs::remove_file(&socket);
    match handed {
        Ok(()) => {
            host.mark_handed_off();
            tracing::info!(
                event = "host.handoff.done",
                pid = child.id(),
                "handed over to a newer host"
            );
            Ok(())
        }
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            tracing::warn!(?error, "the handoff failed; this host keeps going");
            Err(error)
        }
    }
}

fn hand_over(
    host: &Host,
    listener: &std::os::unix::net::UnixListener,
    token: &str,
) -> Result<(), HostError> {
    let (mut stream, _) = accept_with_timeout(listener, READY_TIMEOUT).map_err(failed)?;
    stream.set_nonblocking(false).map_err(failed)?;
    stream
        .set_write_timeout(Some(READY_TIMEOUT))
        .map_err(failed)?;
    stream
        .set_read_timeout(Some(READY_TIMEOUT))
        .map_err(failed)?;
    if read_line_unbuffered(&mut stream)
        .map_err(failed)?
        .trim_end()
        != token
    {
        return Err(HostError::Denied(
            "the importing host didn't know the token".into(),
        ));
    }
    if !host.terminals().pause_readers(READERS_PAUSE) {
        host.terminals().resume_readers();
        return Err(failed("a terminal kept reading"));
    }
    let processes = host.runtime().block_on(host.processes().export());
    let terminals = host.terminals().export();
    let manifest = Manifest {
        version: HANDOFF_VERSION,
        source_version: crate::host::server::VERSION.to_owned(),
        protocol: PROTOCOL_VERSION,
        channel: host.paths().channel.clone(),
        session: host.paths().session.clone(),
        terminals: terminals.iter().map(|(record, _)| record.clone()).collect(),
        processes: processes.iter().map(|(record, _)| record.clone()).collect(),
        tokens: host.runs().tokens(),
    };
    let sent = (|| -> std::io::Result<()> {
        write_line(&mut stream, &serde_json::to_string(&manifest)?)?;
        expect_line(&mut stream, "validated", READY_TIMEOUT)?;
        use std::os::fd::AsRawFd as _;
        let raw: Vec<i32> = terminals
            .iter()
            .map(|(_, fd)| fd.as_raw_fd())
            .chain(
                processes
                    .iter()
                    .flat_map(|(_, fds)| fds.iter().map(|fd| fd.as_raw_fd())),
            )
            .collect();
        send_fds(&stream, &raw)?;
        expect_line(&mut stream, "restored", READY_TIMEOUT)?;
        expect_line(&mut stream, "ready", READY_TIMEOUT)?;
        write_line(&mut stream, "committed")?;
        Ok(())
    })();
    match sent {
        Ok(()) => {
            let _ = expect_line(&mut stream, "owned", OWNED_ACK_TIMEOUT);
            Ok(())
        }
        Err(error) => {
            for (record, fds) in processes {
                let _entered = host.runtime().enter();
                host.processes().adopt(record, fds);
            }
            host.terminals().resume_readers();
            Err(failed(error))
        }
    }
}

pub(crate) fn receive(socket: &Path, token: &str) -> std::io::Result<(Imported, UnixStream)> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(READY_TIMEOUT))?;
    stream.set_write_timeout(Some(READY_TIMEOUT))?;
    write_line(&mut stream, token)?;
    let line = read_line_unbuffered(&mut stream)?;
    let manifest: Manifest = serde_json::from_str(&line).map_err(std::io::Error::other)?;
    // The JSON handoff format stayed at version 1. New terminal fields
    // have serde defaults, even though normal client traffic changed.
    if manifest.version != HANDOFF_VERSION || !(1..=PROTOCOL_VERSION).contains(&manifest.protocol) {
        return Err(std::io::Error::other(format!(
            "this host can't take over from Misty {}",
            manifest.source_version
        )));
    }
    SessionPaths::locate(&manifest.channel, &manifest.session).map_err(std::io::Error::other)?;
    write_line(&mut stream, "validated")?;
    let raw = recv_fds(&stream, manifest.fd_count())?;
    // SAFETY: recv_fds hands over descriptors the kernel just created in this process; each is owned once.
    let fds = raw
        .into_iter()
        .map(|fd| unsafe { OwnedFd::from_raw_fd(fd) })
        .collect();
    write_line(&mut stream, "restored")?;
    write_line(&mut stream, "ready")?;
    expect_line(&mut stream, "committed", READY_TIMEOUT)?;
    write_line(&mut stream, "owned")?;
    Ok((Imported { manifest, fds }, stream))
}

pub(crate) fn adopt(host: &Arc<Host>, imported: Imported) {
    let Imported { manifest, fds } = imported;
    host.runs().restore_tokens(manifest.tokens);
    let mut fds = fds.into_iter();
    for record in manifest.terminals {
        if let Some(fd) = fds.next() {
            host.terminals().adopt(record, fd);
        }
    }
    let _entered = host.runtime().enter();
    for record in manifest.processes {
        let wanted = 2 + usize::from(record.stdin);
        let taken: Vec<OwnedFd> = fds.by_ref().take(wanted).collect();
        if taken.len() == wanted {
            host.processes().adopt(record, taken);
        }
    }
    let left: Vec<i32> = fds.map(|fd| fd.into_raw_fd()).collect();
    close_raw_fds(&left);
}
