//! The one way out of the command lock, for a command that may reach some hosts.
//!
//! The operating system can only allow or refuse whole ports, so a locked command reaches nothing but one port on this
//! computer. What listens there is this proxy. It opens a connection only to the hosts that were allowed, looks up their
//! addresses itself, and never opens one to a private address. It closes with the command.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::files::sandbox::command_lock::{resolve_approved_network_host, split_host_and_port};

const LONGEST_REQUEST: usize = 64 * 1024;
const MOST_CONNECTIONS: usize = 128;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// Opens a connection to a host that was allowed.
pub(crate) type Dial = fn(&str, u16) -> io::Result<TcpStream>;

/// Looks up the host now and connects to one of its public addresses.
pub(crate) fn dial_public(host: &str, port: u16) -> io::Result<TcpStream> {
    let named = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let mut last = io::Error::other("The host has no address.");
    for (ip, port) in resolve_approved_network_host(&named).map_err(io::Error::other)? {
        match TcpStream::connect_timeout(&SocketAddr::new(ip, port), CONNECT_TIMEOUT) {
            Ok(stream) => return Ok(stream),
            Err(error) => last = error,
        }
    }
    Err(last)
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The hosts that were allowed, each with its ports.
type Allowed = Vec<(String, Vec<u16>)>;

struct Door {
    allowed: Allowed,
    dial: Dial,
    closed: AtomicBool,
    next: AtomicU64,
    /// Both ends of every open connection, so that closing the door ends them. The two ends of one have the same number.
    open: Mutex<Vec<(u64, TcpStream)>>,
}

fn goes_to(allowed: &Allowed, host: &str, port: u16) -> bool {
    allowed
        .iter()
        .any(|(name, ports)| name == host && ports.contains(&port))
}

/// Takes connections until the door closes.
fn listens(listener: TcpListener, door: &Arc<Door>) -> JoinHandle<()> {
    let kept = Arc::clone(door);
    std::thread::spawn(move || {
        while !kept.closed.load(Ordering::SeqCst) {
            let Ok((stream, _)) = listener.accept() else {
                wait_for_one(&listener);
                continue;
            };
            if stream.set_nonblocking(false).is_err() || Arc::strong_count(&kept) > MOST_CONNECTIONS
            {
                continue;
            }
            let door = Arc::clone(&kept);
            std::thread::spawn(move || door.serve(stream));
        }
    })
}

pub(crate) struct Doorway {
    door: Arc<Door>,
    port: u16,
    listens: Option<JoinHandle<()>>,
}

impl Doorway {
    /// A door on a free port of this computer.
    #[cfg(any(test, target_os = "macos"))]
    pub(crate) fn open(hosts: &[String], dial: Dial) -> Result<Self, String> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(failed)?;
        Self::on(listener, hosts, dial)
    }

    /// `hosts` are names or addresses, each with a port or without. Without one, the ports of the web are meant.
    pub(crate) fn on(listener: TcpListener, hosts: &[String], dial: Dial) -> Result<Self, String> {
        let allowed = hosts
            .iter()
            .map(|host| {
                let (name, port) = split_host_and_port(host.trim())?;
                Ok((plain(name), port.map_or(vec![443, 80], |port| vec![port])))
            })
            .collect::<Result<Vec<_>, String>>()?;
        listener.set_nonblocking(true).map_err(failed)?;
        let port = listener.local_addr().map_err(failed)?.port();
        let door = Arc::new(Door {
            allowed,
            dial,
            closed: AtomicBool::new(false),
            next: AtomicU64::new(0),
            open: Mutex::new(Vec::new()),
        });
        let listens = listens(listener, &door);
        Ok(Self {
            door,
            port,
            listens: Some(listens),
        })
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }
}

/// What makes programs go through the door on a port. Each reads another of these names.
pub(crate) fn env_for(port: u16) -> Vec<(&'static str, String)> {
    let address = format!("http://127.0.0.1:{port}");
    [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "npm_config_proxy",
        "npm_config_https_proxy",
    ]
    .into_iter()
    .map(|name| (name, address.clone()))
    .chain([("NODE_USE_ENV_PROXY", "1".to_owned())])
    .collect()
}

fn failed(error: io::Error) -> String {
    format!("Could not open the way to the network: {error}")
}

/// Waits for a connection, and looks up now and then to notice that the door has closed.
fn wait_for_one(listener: &TcpListener) {
    let mut waits = libc::pollfd {
        fd: listener.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: one descriptor that `listener` keeps open.
    unsafe {
        libc::poll(&mut waits, 1, 50);
    }
}

impl Drop for Doorway {
    fn drop(&mut self) {
        self.door.closed.store(true, Ordering::SeqCst);
        if let Some(listens) = self.listens.take() {
            let _ = listens.join();
        }
        for (_, stream) in lock(&self.door.open).drain(..) {
            hang_up(&stream);
        }
    }
}

fn hang_up(stream: &TcpStream) {
    let _ = stream.shutdown(Shutdown::Both);
}

fn plain(host: &str) -> String {
    host.trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// Where a request wants to go, and what of it goes on to there.
struct Wanted {
    host: String,
    port: u16,
    /// Empty for a tunnel. Then everything after the answer goes on as it is.
    first: Vec<u8>,
}

/// Reads `CONNECT host:port`, or a request that names the whole address.
fn wanted(head: &str) -> Option<Wanted> {
    let (line, rest) = head.split_once("\r\n")?;
    let mut parts = line.split(' ');
    let (method, target, version) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !version.starts_with("HTTP/1.") {
        return None;
    }
    if method == "CONNECT" {
        let (host, port) = split_host_and_port(target).ok()?;
        return Some(Wanted {
            host: plain(host),
            port: port?,
            first: Vec::new(),
        });
    }
    let address = target.strip_prefix("http://")?;
    let (authority, path) = match address.find('/') {
        Some(at) => address.split_at(at),
        None => (address, "/"),
    };
    let (host, port) = split_host_and_port(authority).ok()?;
    // One request each, so that a second one can't name another host without being looked at.
    let mut first = format!("{method} {path} {version}\r\n");
    for header in rest.split("\r\n").filter(|header| !header.is_empty()) {
        let name = header.split(':').next().unwrap_or_default().trim();
        if !["proxy-connection", "proxy-authorization", "connection"]
            .contains(&name.to_ascii_lowercase().as_str())
        {
            first.push_str(header);
            first.push_str("\r\n");
        }
    }
    first.push_str("Connection: close\r\n\r\n");
    Some(Wanted {
        host: plain(host),
        port: port.unwrap_or(80),
        first: first.into_bytes(),
    })
}

impl Door {
    fn keep(&self, number: u64, stream: &TcpStream) -> io::Result<()> {
        let stream = stream.try_clone()?;
        let mut open = lock(&self.open);
        if self.closed.load(Ordering::SeqCst) {
            return Err(io::Error::other("The command has ended."));
        }
        open.push((number, stream));
        Ok(())
    }

    fn serve(&self, mut inside: TcpStream) {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let _ = self.pass(number, &mut inside);
        hang_up(&inside);
        lock(&self.open).retain(|(open, _)| *open != number);
    }

    fn pass(&self, number: u64, inside: &mut TcpStream) -> io::Result<()> {
        self.keep(number, inside)?;
        inside.set_read_timeout(Some(REQUEST_TIMEOUT))?;
        let mut read = Vec::new();
        let end = loop {
            if let Some(at) = read.windows(4).position(|part| part == b"\r\n\r\n") {
                break at + 4;
            }
            let mut part = [0u8; 4096];
            let count = inside.read(&mut part)?;
            if count == 0 || read.len() + count > LONGEST_REQUEST {
                return Ok(());
            }
            read.extend_from_slice(&part[..count]);
        };
        let rest = read.split_off(end);
        let Some(asked) = std::str::from_utf8(&read).ok().and_then(wanted) else {
            return refuse(
                inside,
                "400 Bad Request",
                "This isn't a request for a host.",
            );
        };
        if !goes_to(&self.allowed, &asked.host, asked.port) {
            let why = format!(
                "This command may not reach {}:{}. Only the hosts it was allowed can be reached.",
                asked.host, asked.port
            );
            return refuse(inside, "403 Forbidden", &why);
        }
        let mut outside = match (self.dial)(&asked.host, asked.port) {
            Ok(outside) => outside,
            Err(error) => {
                let why = format!("{} can't be reached: {error}", asked.host);
                return refuse(inside, "502 Bad Gateway", &why);
            }
        };
        self.keep(number, &outside)?;
        inside.set_read_timeout(None)?;
        if asked.first.is_empty() {
            inside.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")?;
        } else {
            outside.write_all(&asked.first)?;
        }
        outside.write_all(&rest)?;
        let (mut from_inside, mut to_outside) = (inside.try_clone()?, outside.try_clone()?);
        let sends = std::thread::spawn(move || {
            let _ = io::copy(&mut from_inside, &mut to_outside);
            let _ = to_outside.shutdown(Shutdown::Write);
        });
        let _ = io::copy(&mut outside, inside);
        hang_up(inside);
        hang_up(&outside);
        let _ = sends.join();
        Ok(())
    }
}

fn refuse(inside: &mut TcpStream, status: &str, why: &str) -> io::Result<()> {
    write!(
        inside,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{why}",
        why.len()
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A host that answers every connection with how the request begins.
    pub(crate) fn stand_in_host() -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut part = [0u8; 4096];
                    let count = stream.read(&mut part).unwrap_or(0);
                    let asked = String::from_utf8_lossy(&part[..count]).into_owned();
                    let said = asked.lines().next().unwrap_or_default().to_owned();
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
                        said.len()
                    );
                });
            }
        });
        port
    }

    /// Stands in for a public host: whatever name was allowed is the one on this port.
    pub(crate) fn dial_here(_host: &str, port: u16) -> io::Result<TcpStream> {
        TcpStream::connect(("127.0.0.1", port))
    }

    fn asks(door: &Doorway, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", door.port())).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn only_the_allowed_hosts_and_ports_are_reached() {
        let host = stand_in_host();
        let door = Doorway::open(&[format!("Good.example:{host}")], dial_here).unwrap();
        let plain = asks(
            &door,
            &format!("GET http://good.example:{host}/a?b HTTP/1.1\r\nHost: good.example\r\nProxy-Connection: keep-alive\r\n\r\n"),
        );
        assert!(plain.ends_with("GET /a?b HTTP/1.1"), "{plain}");
        let tunnel = asks(
            &door,
            &format!(
                "CONNECT good.example:{host} HTTP/1.1\r\n\r\nGET /in-the-tunnel HTTP/1.1\r\n\r\n"
            ),
        );
        assert!(tunnel.starts_with("HTTP/1.1 200 Connection established"));
        assert!(tunnel.ends_with("GET /in-the-tunnel HTTP/1.1"), "{tunnel}");
        for target in [
            format!("CONNECT evil.example:{host} HTTP/1.1"),
            format!("CONNECT good.example.evil.example:{host} HTTP/1.1"),
            "CONNECT good.example:22 HTTP/1.1".to_owned(),
            format!("CONNECT 127.0.0.1:{host} HTTP/1.1"),
            format!("GET http://good.example@evil.example:{host}/ HTTP/1.1"),
        ] {
            let answer = asks(&door, &format!("{target}\r\n\r\n"));
            assert!(answer.starts_with("HTTP/1.1 403"), "{target}: {answer}");
        }
        for nonsense in [
            "GET /no-host HTTP/1.1",
            "CONNECT good.example HTTP/1.1",
            "hello",
        ] {
            let answer = asks(&door, &format!("{nonsense}\r\n\r\n"));
            assert!(answer.starts_with("HTTP/1.1 400"), "{nonsense}: {answer}");
        }
    }

    #[test]
    fn a_host_that_is_this_computer_is_never_reached() {
        let error = dial_public("127.0.0.1", 80).unwrap_err();
        assert!(error.to_string().contains("Private"), "{error}");
        assert!(dial_public("::1", 80).is_err());
        assert!(dial_public("localhost", 80).is_err());
    }

    #[test]
    fn closing_the_door_ends_what_is_open() {
        let quiet = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = quiet.local_addr().unwrap().port();
        let door = Doorway::open(&[format!("good.example:{port}")], dial_here).unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", door.port())).unwrap();
        write!(stream, "CONNECT good.example:{port} HTTP/1.1\r\n\r\n").unwrap();
        let mut answer = [0u8; 12];
        stream.read_exact(&mut answer).unwrap();
        drop(door);
        // It would wait forever: the host on the other side never says anything.
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut rest = Vec::new();
        assert!(stream
            .read_to_end(&mut rest)
            .is_ok_and(|_| rest.starts_with(b" ")));
    }
}
