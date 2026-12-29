//! Finds what a locked command started and left behind.
//!
//! A program can leave the group that its command was started in, and go on after the command has ended, its time is up
//! or the person pressed Stop. It can't leave its sandbox, so that is what it is known by: Misty makes two empty files
//! for each command, and only that command's sandbox opens the first and closes the second.

use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

use crate::files::sandbox::chase::{self, Whose};
use crate::files::sandbox::seatbelt::PROC_UID_ONLY;

const OPEN: &str = "open";
const CLOSED: &str = "closed";
const HELD: &str = "held";
const SANDBOX_FILTER_PATH: libc::c_int = 1;

/// The rules that go last in a command's profile.
pub(crate) const RULES: &str = r#"
(allow file-read* (literal (param "MARK_OPEN")))
(deny file-read* file-write* (literal (param "MARK_CLOSED")))
"#;

// The system's own library has this, and browsers use it, but no header declares it.
extern "C" {
    fn sandbox_check(
        pid: libc::pid_t,
        operation: *const libc::c_char,
        kind: libc::c_int,
        ...
    ) -> libc::c_int;
    static SANDBOX_CHECK_NO_REPORT: libc::c_int;
}

pub(crate) struct Marks {
    folder: PathBuf,
    /// Locked for as long as the program that started the command lives.
    _held: File,
}

/// Where the marks of every command are. No command may change anything there.
fn all_marks() -> io::Result<PathBuf> {
    let folder = std::env::temp_dir().join("misty-commands");
    std::fs::create_dir_all(&folder)?;
    folder.canonicalize()
}

impl Marks {
    pub(crate) fn new() -> io::Result<Self> {
        Self::within(&all_marks()?)
    }

    fn within(all: &Path) -> io::Result<Self> {
        // It gets its name once it is held, or another Misty that starts now would take it for one left behind.
        let made = tempfile::Builder::new().prefix(".new-").tempdir_in(all)?;
        for mark in [OPEN, CLOSED] {
            File::create(made.path().join(mark))?;
        }
        let held = File::create(made.path().join(HELD))?;
        held.lock()?;
        let folder = all.join(uuid::Uuid::new_v4().to_string());
        std::fs::rename(made.path(), &folder)?;
        Ok(Self {
            folder,
            _held: held,
        })
    }

    pub(crate) fn open(&self) -> PathBuf {
        self.folder.join(OPEN)
    }

    pub(crate) fn closed(&self) -> PathBuf {
        self.folder.join(CLOSED)
    }

    /// Ends every program that is still in the command's sandbox. False when some were too quick.
    pub(crate) fn end_all(&self) -> bool {
        end_all_with(&self.folder)
    }
}

impl Drop for Marks {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn may_read(pid: libc::pid_t, path: &std::ffi::CStr) -> libc::c_int {
    // SAFETY: both strings end with a nul and outlive the call, which only asks.
    unsafe {
        sandbox_check(
            pid,
            c"file-read-data".as_ptr(),
            SANDBOX_FILTER_PATH | SANDBOX_CHECK_NO_REPORT,
            path.as_ptr(),
        )
    }
}

fn is_alive(pid: libc::pid_t) -> bool {
    const ENDED: u32 = 5;
    // SAFETY: the answer is written into a local value of the size that is given.
    unsafe {
        let mut about: libc::proc_bsdinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        let about_it = std::ptr::from_mut(&mut about).cast();
        libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, about_it, size) == size
            && about.pbi_status != ENDED
    }
}

fn everything_running() -> Vec<libc::pid_t> {
    let size = std::mem::size_of::<libc::pid_t>();
    let mut pids = vec![0; crate::files::sandbox::seatbelt::running_processes() as usize + 256];
    // SAFETY: the list writes at most as many bytes as the buffer has.
    let bytes = unsafe {
        libc::proc_listpids(
            PROC_UID_ONLY,
            libc::getuid(),
            pids.as_mut_ptr().cast(),
            (pids.len() * size) as libc::c_int,
        )
    };
    pids.truncate(bytes.max(0) as usize / size);
    pids
}

fn end_all_with(folder: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let name = |mark: &str| std::ffi::CString::new(folder.join(mark).as_os_str().as_bytes());
    let (Ok(open), Ok(closed)) = (name(OPEN), name(CLOSED)) else {
        return false;
    };
    chase::end_all(everything_running, |pid| {
        // The answer about a program that isn't there is that it may read nothing.
        match (may_read(pid, &open), may_read(pid, &closed)) {
            (0, 0) => Whose::Others,
            (0, _) => Whose::TheCommands,
            _ if is_alive(pid) => Whose::Others,
            _ => Whose::Gone,
        }
    })
}

/// Ends what the commands of a Misty that is gone left running.
pub fn end_left_behind() {
    if let Ok(all) = all_marks() {
        end_left_in(&all);
    }
}

fn end_left_in(all: &Path) {
    for left in std::fs::read_dir(all).into_iter().flatten().flatten() {
        let folder = left.path();
        if left.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(held) = File::open(folder.join(HELD)) else {
            continue;
        };
        match held.try_lock() {
            Ok(()) => {
                end_all_with(&folder);
                let _ = std::fs::remove_dir_all(&folder);
            }
            Err(TryLockError::WouldBlock | TryLockError::Error(_)) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Child, Command, Stdio};

    use super::*;

    fn is_running(child: &mut Child) -> bool {
        child.try_wait().unwrap().is_none()
    }

    /// A program in a sandbox that has the marks of one command.
    fn in_sandbox(marks: &Marks) -> Child {
        let profile =
            format!("(version 1)(allow default)(deny file-read* (subpath (param \"ALL\"))){RULES}");
        let all = marks.folder.parent().unwrap().to_path_buf();
        let defines = [
            ("ALL", all.as_path()),
            ("MARK_OPEN", &marks.open()),
            ("MARK_CLOSED", &marks.closed()),
        ];
        let mut child = Command::new(crate::files::sandbox::macos::SANDBOX_EXEC)
            .args(crate::files::sandbox::macos::arguments(&profile, &defines))
            .args(["/bin/sh", "-c", "echo in; exec /bin/sleep 60"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = [0; 3];
        io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut said).unwrap();
        child
    }

    #[test]
    fn only_the_programs_of_one_command_are_ended() {
        let all = tempfile::tempdir().unwrap();
        let all = all.path().canonicalize().unwrap();
        let (mine, other) = (Marks::within(&all).unwrap(), Marks::within(&all).unwrap());
        let (mut one, mut two) = (in_sandbox(&mine), in_sandbox(&other));
        let mut free = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        assert!(mine.end_all());
        assert!(!one.wait().unwrap().success());
        assert!(is_running(&mut two) && is_running(&mut free));
        // Those of a Misty that still lives are left alone.
        end_left_in(&all);
        assert!(is_running(&mut two));
        // And ended once it is gone: its file isn't held any more.
        let folder = other.folder.clone();
        let Marks { .. } = &other;
        other._held.unlock().unwrap();
        end_left_in(&all);
        assert!(!two.wait().unwrap().success());
        assert!(!folder.exists());
        assert!(is_running(&mut free));
        free.kill().unwrap();
        free.wait().unwrap();
    }
}
