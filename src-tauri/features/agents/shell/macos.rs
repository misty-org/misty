use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{atomic::AtomicBool, Arc},
    time::Duration,
};

use super::{
    daemon, exit_watcher::ExitWatcher, process_tree::Tree, tools, ShellOutcome, ShellRequest,
};

const BASE_PROFILE: &str = r#"
(version 1)
(deny default)
(allow process-fork)
(allow process-exec (literal (param "TOOL")))
(allow signal (target same-sandbox))
(allow sysctl-read)
(allow file-read-metadata)
(allow file-read*
  (literal (param "TOOL")) (subpath (param "TOOLS"))
  (subpath "/System/Library") (subpath "/usr/lib")
  (subpath "/System/Volumes/Preboot/Cryptexes/OS/System/Library")
  (subpath "/System/Volumes/Preboot/Cryptexes/OS/usr/lib")
  (subpath "/private/var/db/timezone") (literal "/private/etc/localtime")
  (literal "/") (literal "/etc") (literal "/var") (literal "/tmp") (literal "/private")
  (literal "/private/var") (literal "/dev") (literal "/dev/null") (literal "/dev/zero")
  (literal "/dev/urandom") (literal "/dev/random") (literal "/dev/tty") (subpath "/dev/fd"))
(allow file-write-data (literal "/dev/null") (literal "/dev/zero") (literal "/dev/tty") (subpath "/dev/fd"))
(allow file-ioctl (literal "/dev/null") (literal "/dev/tty"))
(allow mach-lookup
  (global-name "com.apple.system.opendirectoryd.libinfo")
  (global-name "com.apple.system.logger")
  (global-name "com.apple.logd")
  (global-name "com.apple.diagnosticd")
  (global-name "com.apple.system.notification_center"))
(allow ipc-posix-shm-read-data (ipc-posix-name "apple.shm.notification_center"))
(allow ipc-posix-shm-read-metadata)
(allow file-read* file-write* (subpath (param "WORKSPACE")))
(deny network*)
"#;

const SECRET_FILES: &str = r#"
(deny file-read* file-write*
  (regex #"/\.env(\.[^/]*)?$")
  (regex #"/\.(ssh|aws|gnupg|kube|docker)(/|$)")
  (regex #"/(id_rsa|id_dsa|id_ecdsa|id_ed25519|credentials|\.netrc|\.npmrc|\.pypirc)$")
  (regex #"\.(pem|key|p12|pfx|keystore|env)$"))
"#;

fn folder_rules(param: &str, writable: bool) -> String {
    let mut rules = format!("(allow file-read* (subpath (param \"{param}\")))\n");
    if writable {
        rules.push_str(&format!(
            "(allow file-write* (subpath (param \"{param}\")))\n\
             (deny file-write-unlink file-link file-write-xattr (subpath (param \"{param}\")))\n\
             (deny file-write* (require-all (subpath (param \"{param}\")) (regex #\"/\\.(git|githooks|husky|envrc)(/|$)\")))\n",
        ));
    }
    rules
}

const TERMINAL_RULES: &str = r#"
(allow file-read* file-write-data file-ioctl (literal (param "TTY")))
"#;

const PROC_UID_ONLY: u32 = 4;

fn running_processes() -> u64 {
    // SAFETY: a null buffer only asks for the size the list would take.
    let bytes =
        unsafe { libc::proc_listpids(PROC_UID_ONLY, libc::getuid(), std::ptr::null_mut(), 0) };
    (bytes.max(0) as u64) / std::mem::size_of::<libc::pid_t>() as u64
}

const EXTRA_PROCESSES: u64 = 512;

const MAX_INHERITED_FILES: u64 = 1 << 20;

fn mark_changed_files(root: &Path, since: std::time::SystemTime) {
    use file_access::{fs, quarantine};
    let mut queue = vec![root.to_path_buf()];
    let mut seen = 0;
    while let Some(folder) = queue.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_MARKED_ENTRIES {
                return;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                queue.push(entry.path());
            } else if kind.is_file()
                && entry
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .is_ok_and(|modified| modified >= since)
            {
                quarantine::mark_from_agent(&entry.path());
            }
        }
    }
}

const MAX_MARKED_ENTRIES: usize = 200_000;

struct Started {
    child: std::process::Child,
    watcher: Option<ExitWatcher>,
}

impl daemon::Running for Started {
    fn pid(&self) -> Option<u32> {
        Some(self.child.id())
    }

    fn end(mut self: Box<Self>) {
        // SAFETY: the daemon leads its own process group; this only signals that group.
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGKILL);
        }
        let _ = self.child.wait();
        drop(self.watcher.take());
    }
}

fn start(
    workspace: &Path,
    folder: Option<&Path>,
    writable: bool,
) -> Result<daemon::Started, String> {
    use std::os::unix::process::CommandExt;
    let max_processes = running_processes() + EXTRA_PROCESSES;
    let tools = tools::ready()?;
    let mut profile = BASE_PROFILE.to_owned();
    let mut defines: Vec<(&str, &Path)> = Vec::new();
    if folder.is_some() {
        profile.push_str(&folder_rules("FOLDER", writable));
    }
    profile.push_str(SECRET_FILES);
    if let Some(root) = folder {
        defines.push(("FOLDER", root));
    }
    defines.push(("WORKSPACE", workspace));
    defines.push(("TOOLS", &tools.folder));
    defines.push(("TOOL", &tools.program));
    let mut command = std::process::Command::new(sandbox::macos::SANDBOX_EXEC);
    command
        .args(sandbox::macos::arguments(&profile, &defines))
        .arg(&tools.program)
        .arg("shell")
        .current_dir(workspace)
        .env_clear()
        .env("PATH", &tools.folder)
        .env("HOME", workspace)
        .env("TMPDIR", workspace.join(".tmp"))
        .env("LANG", "en_US.UTF-8")
        .env("TERM", "dumb")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    // SAFETY: only fcntl, getrlimit and setrlimit run between fork and exec.
    unsafe {
        command.pre_exec(move || {
            let mut open_limit: libc::rlimit = std::mem::zeroed();
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut open_limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            for file in 3..open_limit.rlim_cur.min(MAX_INHERITED_FILES) as libc::c_int {
                libc::fcntl(file, libc::F_SETFD, libc::FD_CLOEXEC);
            }
            sandbox::macos::set_limits(&[
                (libc::RLIMIT_CPU, 600),
                (libc::RLIMIT_FSIZE, 1024 * 1024 * 1024),
                (libc::RLIMIT_NOFILE, 1024),
                (libc::RLIMIT_CORE, 0),
                (libc::RLIMIT_NPROC, max_processes),
            ])
        });
    }
    let mut child = command
        .spawn()
        .map_err(|_| "shell_start_failed".to_owned())?;
    let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        Box::new(Started {
            child,
            watcher: None,
        })
        .end_now();
        return Err("shell_start_failed".to_owned());
    };
    let watcher = ExitWatcher::start(child.id() as i32).ok();
    if watcher.is_none() {
        Box::new(Started { child, watcher }).end_now();
        return Err("shell_start_failed".to_owned());
    }
    Ok((
        Box::new(Started { child, watcher }),
        Box::new(input),
        Box::new(output),
    ))
}

impl Started {
    fn end_now(self: Box<Self>) {
        daemon::Running::end(self);
    }
}

fn tty_of(master: std::os::fd::RawFd) -> Result<PathBuf, String> {
    use std::os::unix::ffi::OsStrExt;
    let mut name = [0 as libc::c_char; 128];
    // SAFETY: TIOCPTYGNAME writes the slave's name, at most 128 bytes with its nul, into the buffer.
    if unsafe { libc::ioctl(master, libc::TIOCPTYGNAME as libc::c_ulong, name.as_mut_ptr()) } != 0 {
        return Err("The terminal could not be opened.".into());
    }
    // SAFETY: the kernel ended the name with a nul inside the buffer.
    let name = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) };
    Ok(PathBuf::from(std::ffi::OsStr::from_bytes(name.to_bytes())))
}

fn open_tty(tty: &Path) -> Result<std::fs::File, String> {
    use std::os::fd::FromRawFd;
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(tty.as_os_str().as_bytes())
        .map_err(|_| "The terminal could not be opened.".to_owned())?;
    // SAFETY: the path is a nul-terminated string that lives across the call.
    let fd = unsafe {
        libc::open(
            path.as_ptr(),
            libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err("The terminal could not be opened.".into());
    }
    // SAFETY: open returned a descriptor that nothing else owns.
    Ok(unsafe { std::fs::File::from_raw_fd(fd) })
}

pub(crate) fn terminal_command(
    workspace: &Path,
    folders: &[(PathBuf, bool)],
    master: std::os::fd::RawFd,
) -> Result<std::process::Command, String> {
    use std::os::unix::process::CommandExt;
    let max_processes = running_processes() + EXTRA_PROCESSES;
    let tools = tools::ready()?;
    let tty = tty_of(master)?;
    let slave = open_tty(&tty)?;
    let params: Vec<String> = (0..folders.len())
        .map(|index| format!("FOLDER{index}"))
        .collect();
    let mut profile = BASE_PROFILE.to_owned();
    for (param, (_, writable)) in params.iter().zip(folders) {
        profile.push_str(&folder_rules(param, *writable));
    }
    profile.push_str(TERMINAL_RULES);
    profile.push_str(SECRET_FILES);
    let mut defines: Vec<(&str, &Path)> = params
        .iter()
        .zip(folders)
        .map(|(param, (root, _))| (param.as_str(), root.as_path()))
        .collect();
    defines.push(("WORKSPACE", workspace));
    defines.push(("TOOLS", &tools.folder));
    defines.push(("TOOL", &tools.program));
    defines.push(("TTY", &tty));
    let input = slave
        .try_clone()
        .map_err(|_| "The terminal could not be opened.".to_owned())?;
    let output = slave
        .try_clone()
        .map_err(|_| "The terminal could not be opened.".to_owned())?;
    let mut command = std::process::Command::new(sandbox::macos::SANDBOX_EXEC);
    command
        .args(sandbox::macos::arguments(&profile, &defines))
        .arg(&tools.program)
        .arg("terminal")
        .current_dir(workspace)
        .env_clear()
        .env("PATH", &tools.folder)
        .env("HOME", workspace)
        .env("TMPDIR", workspace)
        .stdin(input)
        .stdout(output)
        .stderr(slave);
    // SAFETY: only signal, setsid, ioctl, fcntl, getrlimit and setrlimit run between fork and exec.
    unsafe {
        command.pre_exec(move || {
            for signal in [
                libc::SIGCHLD,
                libc::SIGHUP,
                libc::SIGINT,
                libc::SIGQUIT,
                libc::SIGTERM,
                libc::SIGALRM,
            ] {
                libc::signal(signal, libc::SIG_DFL);
            }
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::ioctl(0, libc::TIOCSCTTY as libc::c_ulong, 0) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            let mut open_limit: libc::rlimit = std::mem::zeroed();
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut open_limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            for file in 3..open_limit.rlim_cur.min(MAX_INHERITED_FILES) as libc::c_int {
                libc::fcntl(file, libc::F_SETFD, libc::FD_CLOEXEC);
            }
            sandbox::macos::set_limits(&[
                (libc::RLIMIT_FSIZE, 1024 * 1024 * 1024),
                (libc::RLIMIT_NOFILE, 1024),
                (libc::RLIMIT_CORE, 0),
                (libc::RLIMIT_NPROC, max_processes),
            ])
        });
    }
    Ok(command)
}

pub(super) async fn run(
    workspace: &Path,
    request: &ShellRequest,
    timeout: Duration,
    stop: Arc<AtomicBool>,
) -> Result<ShellOutcome, String> {
    let started_at = std::time::SystemTime::now() - Duration::from_secs(2);
    let folder = match &request.folder {
        Some(folder) => Some((
            file_access::fs::canonicalize(&folder.root)
                .map_err(|_| "shell_folder_unavailable".to_owned())?,
            folder.writable,
        )),
        None => None,
    };
    let (link, pid) = daemon::get(workspace, folder.clone(), || {
        start(
            workspace,
            folder.as_ref().map(|(root, _)| root.as_path()),
            folder.as_ref().is_some_and(|(_, writable)| *writable),
        )
    })?;
    let tree = Tree::watch(pid);
    let finished = daemon::run(link, request.command.clone(), timeout, stop).await?;
    if finished.interrupted {
        tree.kill_all();
        daemon::end(workspace);
    } else {
        tree.release();
    }
    if let Some((root, _)) = folder {
        let _ = tokio::task::spawn_blocking(move || mark_changed_files(&root, started_at)).await;
    }
    Ok(ShellOutcome {
        exit_code: finished.exit_code,
        stdout: finished.stdout,
        stderr: finished.stderr,
        timed_out: finished.timed_out,
        truncated: finished.truncated,
        shared_folder: None,
    })
}
