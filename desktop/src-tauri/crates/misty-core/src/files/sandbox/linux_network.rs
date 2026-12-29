//! A network of its own for a locked command. Nothing is in it but one port, and what listens there is on this side.
//!
//! Landlock and seccomp can limit ports but not hosts, so a command that may reach some hosts starts in an empty network.
//! There it opens a port and hands it to Misty, which lets only the allowed hosts through (see `doorway`).
//!
//! No program can leave the namespace it was started in, so that also tells what a command left behind.

use std::io;
use std::net::TcpListener;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

use crate::files::sandbox::chase::{self, Whose};

fn checked(answer: libc::c_int) -> io::Result<libc::c_int> {
    if answer < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(answer)
}

/// The room a control message with one descriptor needs, aligned as the system wants it.
#[repr(C, align(8))]
struct Room([u8; 64]);

/// Brings the command's port over to this side.
pub(crate) struct HandOver {
    here: OwnedFd,
    there: OwnedFd,
    given: Option<TcpListener>,
    own: Option<OwnedFd>,
}

/// The end the command has until it starts.
pub(crate) struct ChildEnd {
    fd: RawFd,
    maps: [Vec<u8>; 2],
}

impl HandOver {
    pub(crate) fn new() -> io::Result<Self> {
        let mut ends = [0; 2];
        // SAFETY: `ends` has room for both descriptors, and each gets one owner.
        unsafe {
            checked(libc::socketpair(
                libc::AF_UNIX,
                libc::SOCK_DGRAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
                0,
                ends.as_mut_ptr(),
            ))?;
            Ok(Self {
                here: OwnedFd::from_raw_fd(ends[0]),
                there: OwnedFd::from_raw_fd(ends[1]),
                given: None,
                own: None,
            })
        }
    }

    pub(crate) fn child_end(&self) -> ChildEnd {
        // SAFETY: both only read who this process is.
        let (user, group) = unsafe { (libc::geteuid(), libc::getegid()) };
        ChildEnd {
            fd: self.there.as_raw_fd(),
            maps: [user, group].map(|id| format!("{id} {id} 1\n").into_bytes()),
        }
    }

    /// Whether the command got as far as opening its port. It sends that before it starts.
    pub(crate) fn is_there(&mut self) -> bool {
        self.meet();
        self.given.is_some()
    }

    /// Takes in what the command sent: first the namespace it is in, then its port.
    fn meet(&mut self) {
        if self.own.is_none() {
            self.own = self.receive().ok();
        }
        if self.own.is_some() && self.given.is_none() {
            self.given = self.receive().ok().map(TcpListener::from);
        }
    }

    /// Ends every program that is still where the command was started. False when some were too quick.
    pub(crate) fn end_all(&mut self) -> bool {
        self.meet();
        let Some(own) = &self.own else {
            return true;
        };
        let Ok(own) = namespace(own.as_raw_fd()) else {
            return false;
        };
        chase::end_all(everything_running, |pid| whose(pid, own))
    }

    pub(crate) fn take(&mut self) -> Result<TcpListener, String> {
        self.is_there();
        self.given
            .take()
            .ok_or_else(|| "The command's way to the network didn't open.".to_owned())
    }

    fn receive(&self) -> io::Result<OwnedFd> {
        let mut byte = [0u8; 1];
        let mut room = Room([0; 64]);
        // SAFETY: every pointer is to a local value that outlives the call, and the descriptor in the answer is new.
        unsafe {
            let mut part = libc::iovec {
                iov_base: byte.as_mut_ptr().cast(),
                iov_len: 1,
            };
            let mut message: libc::msghdr = std::mem::zeroed();
            message.msg_iov = &mut part;
            message.msg_iovlen = 1;
            message.msg_control = room.0.as_mut_ptr().cast();
            message.msg_controllen = room.0.len() as _;
            checked(
                libc::recvmsg(self.here.as_raw_fd(), &mut message, libc::MSG_CMSG_CLOEXEC) as _,
            )?;
            let header = libc::CMSG_FIRSTHDR(&message);
            if header.is_null() || (*header).cmsg_type != libc::SCM_RIGHTS {
                return Err(io::Error::other("Nothing was handed over."));
            }
            let fd = std::ptr::read_unaligned(libc::CMSG_DATA(header).cast::<RawFd>());
            Ok(OwnedFd::from_raw_fd(fd))
        }
    }
}

/// What tells one namespace from every other for as long as it is open.
fn namespace(fd: RawFd) -> io::Result<(libc::dev_t, libc::ino_t)> {
    // SAFETY: the answer is written into a local value.
    unsafe {
        let mut about: libc::stat = std::mem::zeroed();
        checked(libc::fstat(fd, &mut about))?;
        Ok((about.st_dev, about.st_ino))
    }
}

fn everything_running() -> Vec<libc::pid_t> {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect()
}

/// A program is the command's when it is in this namespace, or in one that was made inside it.
fn whose(pid: libc::pid_t, own: (libc::dev_t, libc::ino_t)) -> Whose {
    // Its state is the first letter after its name.
    let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let state = state.rsplit_once(") ").map(|(_, rest)| rest.as_bytes()[0]);
    if matches!(state, None | Some(b'Z' | b'X')) {
        return Whose::Gone;
    }
    match std::fs::File::open(format!("/proc/{pid}/ns/user")) {
        Ok(file) if is_within(&file, own) => Whose::TheCommands,
        Err(error) if error.kind() != io::ErrorKind::PermissionDenied => Whose::Gone,
        _ => Whose::Others,
    }
}

fn is_within(file: &std::fs::File, own: (libc::dev_t, libc::ino_t)) -> bool {
    const NS_GET_PARENT: libc::c_ulong = 0xb702;
    let mut at = file.as_raw_fd();
    let mut parent: Option<OwnedFd>;
    // The system allows no more than this many inside each other.
    for _ in 0..33 {
        if namespace(at).is_ok_and(|here| here == own) {
            return true;
        }
        // SAFETY: the answer is a new descriptor, which gets its owner here, or none.
        parent = unsafe {
            checked(libc::ioctl(at, NS_GET_PARENT as _))
                .ok()
                .map(|fd| OwnedFd::from_raw_fd(fd))
        };
        match &parent {
            Some(parent) => at = parent.as_raw_fd(),
            None => return false,
        }
    }
    false
}

/// Whether this system lets a program have namespaces of its own. Some don't.
pub(crate) fn can_be_apart() -> bool {
    use std::os::unix::process::CommandExt;
    static CAN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CAN.get_or_init(|| {
        let Ok(tries) = HandOver::new() else {
            return false;
        };
        let end = tries.child_end();
        let mut command = std::process::Command::new("/bin/true");
        // SAFETY: that is what it is for.
        unsafe {
            command.pre_exec(move || end.enter(None));
        }
        command.status().is_ok()
    })
}

impl ChildEnd {
    /// Leaves the computer's network for an empty one and hands over where that is. With a `port`, opens it there and
    /// hands that over too.
    ///
    /// # Safety
    /// Only between `fork` and `exec`. It makes plain system calls and allocates nothing.
    pub(crate) unsafe fn enter(&self, port: Option<u16>) -> io::Result<()> {
        checked(libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNET))?;
        // The same person and group as before, so that files keep their owner.
        write_whole(c"/proc/self/setgroups", b"deny")?;
        write_whole(c"/proc/self/uid_map", &self.maps[0])?;
        write_whole(c"/proc/self/gid_map", &self.maps[1])?;
        let own = checked(libc::open(
            c"/proc/self/ns/user".as_ptr(),
            libc::O_RDONLY | libc::O_CLOEXEC,
        ))?;
        self.give(own)?;
        let Some(port) = port else {
            return Ok(());
        };

        let socket = checked(libc::socket(
            libc::AF_INET,
            libc::SOCK_STREAM | libc::SOCK_CLOEXEC,
            0,
        ))?;
        let mut loopback: libc::ifreq = std::mem::zeroed();
        loopback.ifr_name[0] = b'l' as _;
        loopback.ifr_name[1] = b'o' as _;
        loopback.ifr_ifru.ifru_flags = (libc::IFF_UP | libc::IFF_RUNNING) as _;
        checked(libc::ioctl(socket, libc::SIOCSIFFLAGS as _, &loopback))?;
        let mut address: libc::sockaddr_in = std::mem::zeroed();
        address.sin_family = libc::AF_INET as _;
        address.sin_port = port.to_be();
        address.sin_addr.s_addr = libc::INADDR_LOOPBACK.to_be();
        checked(libc::bind(
            socket,
            (&address as *const libc::sockaddr_in).cast(),
            std::mem::size_of::<libc::sockaddr_in>() as _,
        ))?;
        checked(libc::listen(socket, 64))?;
        self.give(socket)
    }

    /// Hands a descriptor over and closes it here.
    unsafe fn give(&self, fd: RawFd) -> io::Result<()> {
        let mut byte = [1u8];
        let mut part = libc::iovec {
            iov_base: byte.as_mut_ptr().cast(),
            iov_len: 1,
        };
        let mut room = Room([0; 64]);
        let size = std::mem::size_of::<RawFd>() as u32;
        let mut message: libc::msghdr = std::mem::zeroed();
        message.msg_iov = &mut part;
        message.msg_iovlen = 1;
        message.msg_control = room.0.as_mut_ptr().cast();
        message.msg_controllen = libc::CMSG_SPACE(size) as _;
        let header = libc::CMSG_FIRSTHDR(&message);
        (*header).cmsg_level = libc::SOL_SOCKET;
        (*header).cmsg_type = libc::SCM_RIGHTS;
        (*header).cmsg_len = libc::CMSG_LEN(size) as _;
        std::ptr::write_unaligned(libc::CMSG_DATA(header).cast::<RawFd>(), fd);
        checked(libc::sendmsg(self.fd, &message, 0) as _)?;
        checked(libc::close(fd))?;
        Ok(())
    }
}

unsafe fn write_whole(path: &std::ffi::CStr, what: &[u8]) -> io::Result<()> {
    let file = checked(libc::open(path.as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC))?;
    let wrote = libc::write(file, what.as_ptr().cast(), what.len());
    let failed = io::Error::last_os_error();
    libc::close(file);
    if wrote != what.len() as isize {
        return Err(failed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    use super::*;
    use crate::files::sandbox::doorway::tests::{dial_here, stand_in_host};
    use crate::files::sandbox::doorway::{env_for, Doorway};

    const PORT: u16 = 47_999;

    /// Runs a script in a network of its own. `None` where the system doesn't let a program have one.
    fn run(hosts: &[String], script: &str) -> Option<(bool, String)> {
        let mut given = HandOver::new().unwrap();
        let gives = given.child_end();
        let mut command = Command::new("sh");
        command
            .args(["-c", script])
            .envs(env_for(PORT))
            .stdout(std::process::Stdio::piped());
        // SAFETY: that is what it is for.
        unsafe {
            command.pre_exec(move || gives.enter(Some(PORT)));
        }
        let Ok(child) = command.spawn() else {
            assert!(!given.is_there());
            return None;
        };
        let _door = Doorway::on(given.take().unwrap(), hosts, dial_here).unwrap();
        let ran = child.wait_with_output().unwrap();
        Some((
            ran.status.success(),
            String::from_utf8_lossy(&ran.stdout).into_owned(),
        ))
    }

    #[test]
    fn a_command_in_its_own_network_reaches_only_what_the_door_lets_through() {
        let host = stand_in_host();
        let hosts = [format!("good.example:{host}")];
        let Some(there) = run(
            &hosts,
            &format!("curl -sS http://good.example:{host}/hello"),
        ) else {
            eprintln!("this system gives a command no network of its own");
            return;
        };
        assert_eq!(there, (true, "GET /hello HTTP/1.1".to_owned()));
        let elsewhere = run(&hosts, &format!("curl -sS http://evil.example:{host}/")).unwrap();
        assert!(elsewhere.1.contains("may not reach evil.example"));
        for script in [
            format!("curl -sS --max-time 5 --noproxy '*' http://127.0.0.1:{host}/"),
            "curl -sS --max-time 5 --noproxy '*' http://1.1.1.1/".to_owned(),
            "getent hosts example.com".to_owned(),
        ] {
            assert!(!run(&hosts, &script).unwrap().0, "{script}");
        }
        // SAFETY: only reads who this is.
        let me = unsafe { libc::geteuid() }.to_string();
        assert_eq!(run(&hosts, "id -u").unwrap().1.trim(), me);
    }

    #[test]
    fn what_a_command_left_behind_is_found_and_nothing_else_is() {
        if !can_be_apart() {
            eprintln!("this system gives a command no namespace of its own");
            return;
        }
        let start = || {
            let given = HandOver::new().unwrap();
            let gives = given.child_end();
            let mut command = Command::new("sh");
            // The second one leaves the group, and the third one goes into a namespace inside this one.
            command
                .args([
                    "-c",
                    "setsid sleep 61 & unshare -U sleep 61 & echo started; wait",
                ])
                .stdout(std::process::Stdio::piped());
            // SAFETY: that is what it is for.
            unsafe {
                command.pre_exec(move || gives.enter(None));
            }
            let mut child = command.spawn().unwrap();
            let mut said = [0; 8];
            io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut said).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));
            (given, child)
        };
        let within = |given: &mut HandOver| {
            given.meet();
            let own = namespace(given.own.as_ref().unwrap().as_raw_fd()).unwrap();
            everything_running()
                .into_iter()
                .filter(|pid| matches!(whose(*pid, own), Whose::TheCommands))
                .count()
        };
        let ((mut one, mut first), (mut two, mut second)) = (start(), start());
        assert!(within(&mut one) >= 3);
        assert!(one.end_all());
        assert!(!first.wait().unwrap().success());
        assert_eq!(within(&mut one), 0);
        assert!(within(&mut two) >= 3);
        assert!(second.try_wait().unwrap().is_none());
        assert!(two.end_all());
        second.wait().unwrap();
    }
}
