use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use misty_core::protocol::{ClientMessage, HostFrame, Request, SessionPaths, StopRuns};

use crate::host::terminal::ipc::LocalStream;

const STOP_WAIT_TIMEOUT: Duration = Duration::from_secs(15);
const STOP_WAIT_POLL: Duration = Duration::from_millis(25);
const MIN_SOCKET_TIMEOUT: Duration = Duration::from_millis(1);

static ACTIVE: OnceLock<SessionPaths> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SessionInfo {
    pub name: String,
    pub running: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection_error: Option<String>,
    pub socket_path: String,
    pub session_dir: String,
}

pub fn set_active(paths: SessionPaths) -> &'static SessionPaths {
    ACTIVE.get_or_init(|| paths)
}

pub fn active() -> Option<&'static SessionPaths> {
    ACTIVE.get()
}

pub fn data_dir() -> PathBuf {
    match active() {
        Some(paths) => paths.dir.clone(),
        None => std::env::temp_dir().join("misty-host"),
    }
}

pub fn session_info(paths: &SessionPaths) -> SessionInfo {
    let connection = crate::host::terminal::ipc::connect_local_stream(&paths.client_socket);
    let running = connection.is_ok();
    let connection_error = connection
        .err()
        .filter(|error| !server_not_running_error(error))
        .map(|error| error.to_string());
    SessionInfo {
        name: paths.session.clone(),
        running,
        connection_error,
        socket_path: paths.client_socket.display().to_string(),
        session_dir: paths.dir.display().to_string(),
    }
}

fn server_not_running_error(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
    )
}

pub fn stop_session(paths: &SessionPaths, runs: StopRuns) -> Result<SessionInfo, String> {
    stop_session_with_timeout(paths, runs, STOP_WAIT_TIMEOUT)
}

fn stop_session_with_timeout(
    paths: &SessionPaths,
    runs: StopRuns,
    timeout: Duration,
) -> Result<SessionInfo, String> {
    let label = format!("host {}", paths.session);
    let deadline = Instant::now() + timeout;
    let stream =
        crate::host::terminal::ipc::connect_local_stream(&paths.client_socket).map_err(|err| {
            format!(
                "{label} is not running or cannot be reached at {}: {err}",
                paths.client_socket.display()
            )
        })?;
    // A program from another build is stopped too, such as before it is replaced.
    let protocol = paths
        .running_host()
        .map_or(misty_core::protocol::PROTOCOL, |running| running.protocol);
    send_stop_request(stream, protocol, runs, deadline)?;
    let sockets = [paths.client_socket.clone()];
    if !wait_until_stopped_until(&sockets, deadline) {
        return Err(format!(
            "{label} did not stop within {}ms; its socket is still reachable at {}",
            timeout.as_millis(),
            paths.client_socket.display()
        ));
    }
    Ok(session_info(paths))
}

fn send_stop_request(
    mut stream: LocalStream,
    protocol: u32,
    runs: StopRuns,
    deadline: Instant,
) -> Result<(), String> {
    use interprocess::local_socket::traits::Stream as _;
    let Some(timeout) = socket_timeout_until(deadline) else {
        return Ok(());
    };
    let _ = stream.set_send_timeout(Some(timeout));
    let _ = stream.set_recv_timeout(Some(timeout));
    let hello = Request {
        req: 1,
        body: ClientMessage::Hello {
            protocol,
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            kind: misty_core::protocol::ClientKind::App,
        },
    };
    let stop = Request {
        req: 2,
        body: ClientMessage::Stop { runs },
    };
    for request in [hello, stop] {
        let sent = request.req;
        if let Err(err) = misty_core::protocol::wire::write_message(&mut stream, &request) {
            return stop_error_allows_wait(&err)
                .then_some(())
                .ok_or(err.to_string());
        }
        loop {
            match misty_core::protocol::wire::read_message::<_, HostFrame>(
                &mut stream,
                misty_core::protocol::wire::MAX_FRAME,
            ) {
                Ok(HostFrame::Reply { req, result }) if req == sent => {
                    result.map_err(|error| error.to_string())?;
                    break;
                }
                Ok(_) => continue,
                Err(err) if stop_error_allows_wait(&err) => return Ok(()),
                Err(err) => return Err(err.to_string()),
            }
        }
    }
    Ok(())
}

fn stop_error_allows_wait(err: &misty_core::protocol::wire::FramingError) -> bool {
    match err {
        misty_core::protocol::wire::FramingError::UnexpectedEof => true,
        misty_core::protocol::wire::FramingError::Io(err) => matches!(
            err.kind(),
            std::io::ErrorKind::BrokenPipe
                | std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::UnexpectedEof
                | std::io::ErrorKind::NotConnected
                | std::io::ErrorKind::TimedOut
                | std::io::ErrorKind::WouldBlock
        ),
        _ => false,
    }
}

fn is_running_at(socket_path: &Path) -> bool {
    socket_path.exists() && crate::host::terminal::ipc::connect_local_stream(socket_path).is_ok()
}

fn wait_until_stopped_until(socket_paths: &[PathBuf], deadline: Instant) -> bool {
    while Instant::now() < deadline {
        if socket_paths.iter().all(|path| !is_running_at(path)) {
            return true;
        }
        std::thread::sleep(STOP_WAIT_POLL.min(time_until(deadline)));
    }
    socket_paths.iter().all(|path| !is_running_at(path))
}

fn time_until(deadline: Instant) -> Duration {
    deadline.saturating_duration_since(Instant::now())
}

fn socket_timeout_until(deadline: Instant) -> Option<Duration> {
    socket_timeout_from_remaining(time_until(deadline))
}

fn socket_timeout_from_remaining(remaining: Duration) -> Option<Duration> {
    if remaining.is_zero() {
        return None;
    }
    Some(remaining.max(MIN_SOCKET_TIMEOUT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_timeouts_are_never_zero_duration() {
        assert_eq!(socket_timeout_from_remaining(Duration::ZERO), None);
        assert_eq!(
            socket_timeout_from_remaining(Duration::from_nanos(1)),
            Some(MIN_SOCKET_TIMEOUT)
        );
        assert_eq!(
            socket_timeout_from_remaining(Duration::from_secs(2)),
            Some(Duration::from_secs(2))
        );
    }

    #[test]
    fn stopping_a_host_that_is_not_running_says_so() {
        let root = tempfile::tempdir().unwrap();
        let paths = SessionPaths::new(root.path(), "rel", "a-2").unwrap();
        let error = stop_session(&paths, StopRuns::End).unwrap_err();
        assert!(error.contains("is not running"), "{error}");
    }
}
