use std::path::{Path, PathBuf};

pub const BASE_PROFILE: &str = r#"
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

pub const SECRET_FILES: &str = r#"
(deny file-read* file-write*
  (regex #"/\.env(\.[^/]*)?$")
  (regex #"/\.(ssh|aws|gnupg|kube|docker)(/|$)")
  (regex #"/(id_rsa|id_dsa|id_ecdsa|id_ed25519|credentials|\.netrc|\.npmrc|\.pypirc)$")
  (regex #"\.(pem|key|p12|pfx|keystore|env)$"))
"#;

pub fn folder_rules(param: &str, writable: bool) -> String {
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

pub const PROC_UID_ONLY: u32 = 4;

pub fn running_processes() -> u64 {
    // SAFETY: a null buffer only asks for the size the list would take.
    let bytes =
        unsafe { libc::proc_listpids(PROC_UID_ONLY, libc::getuid(), std::ptr::null_mut(), 0) };
    (bytes.max(0) as u64) / std::mem::size_of::<libc::pid_t>() as u64
}

pub const EXTRA_PROCESSES: u64 = 512;

pub const MAX_INHERITED_FILES: u64 = 1 << 20;

fn tty_of(master: std::os::fd::RawFd) -> Result<PathBuf, String> {
    use std::os::unix::ffi::OsStrExt;
    let mut name = [0 as libc::c_char; 128];
    // SAFETY: TIOCPTYGNAME writes the slave's name, at most 128 bytes with its nul, into the buffer.
    if unsafe {
        libc::ioctl(
            master,
            libc::TIOCPTYGNAME as libc::c_ulong,
            name.as_mut_ptr(),
        )
    } != 0
    {
        return Err("The terminal could not be opened.".into());
    }
    // SAFETY: the kernel ended the name with a nul inside the buffer.
    let name = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) };
    Ok(PathBuf::from(std::ffi::OsStr::from_bytes(name.to_bytes())))
}

#[allow(
    clippy::disallowed_types,
    reason = "wraps the terminal's own tty descriptor, which no grant covers"
)]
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

pub const PERSON_TERMINAL_PROFILE: &str = r#"
(version 1)
(allow default)
(deny file-write*)
(allow file-write*
  (literal "/dev/null") (literal "/dev/zero") (literal "/dev/tty") (literal "/dev/ptmx")
  (literal "/dev/dtracehelper") (regex #"^/dev/ttys[0-9]+$") (subpath "/dev/fd")
  (subpath "/private/tmp") (subpath "/private/var/tmp") (subpath "/private/var/folders"))
(allow file-write* (subpath (param "WORKSPACE")))
"#;

pub const PERSON_HOME_FILES: &[&str] = &[
    ".claude.json",
    ".zsh_history",
    ".zsh_sessions",
    ".bash_history",
    ".bash_sessions",
    ".lesshst",
    ".viminfo",
    ".python_history",
    ".node_repl_history",
];

fn regex_quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len());
    for character in text.chars() {
        if "\\.^$|?*+()[]{}\"".contains(character) {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted
}

pub fn person_terminal_profile(home: &Path, writable: usize) -> String {
    let mut profile = PERSON_TERMINAL_PROFILE.to_owned();
    for index in 0..writable {
        profile.push_str(&format!(
            "(allow file-write* (subpath (param \"WRITE{index}\")))\n"
        ));
    }
    if let Some(home) = home.to_str() {
        let home = regex_quote(home);
        for name in PERSON_HOME_FILES {
            profile.push_str(&format!(
                "(allow file-write* (regex #\"^{home}/{}($|\\.|/|-)\"))\n",
                regex_quote(name)
            ));
        }
        for name in PERSON_RUN_FILES {
            profile.push_str(&format!(
                "(deny file-write* (regex #\"^{home}/{}($|\\.|/|-)\"))\n",
                regex_quote(name)
            ));
        }
    }
    profile.push_str(HOST_SOCKETS_RULE);
    profile
}

pub const PERSON_RUN_FILES: &[&str] = &[
    ".config/git",
    ".gitconfig",
    ".ssh",
    ".zshrc",
    ".zshenv",
    ".zprofile",
    ".zlogin",
    ".zlogout",
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".bash_logout",
    ".profile",
    ".zcompdump",
];

const HOST_SOCKETS_RULE: &str =
    "(deny file-write* (regex #\"^/private/var/folders/[^/]+/[^/]+/T/mh-[0-9a-f]+\\.sock$\"))\n";

pub struct PersonTerminal<'a> {
    pub shell: &'a Path,
    pub workspace: &'a Path,
    pub writable: &'a [PathBuf],
    pub home: &'a Path,
    pub env: &'a [(String, String)],
    pub master: std::os::fd::RawFd,
}

pub fn person_terminal_command(
    terminal: &PersonTerminal<'_>,
) -> Result<std::process::Command, String> {
    person_pty_command(terminal, true, false)
}

/// The bundled terminal UI owns the PTY directly. Keep all shell sandbox and tty
/// handling, but do not pass a login-shell flag to the application.
pub fn person_tui_command(terminal: &PersonTerminal<'_>) -> Result<std::process::Command, String> {
    person_pty_command(terminal, false, false)
}

// A scratch PTY has no granted project or ambient access to the person's
// home, login scripts, private credentials, other Spaces or shared temp files.
pub fn scratch_terminal_command(
    terminal: &PersonTerminal<'_>,
    login_shell: bool,
) -> Result<std::process::Command, String> {
    person_pty_command(terminal, login_shell, true)
}

fn scratch_terminal_profile(writable: usize) -> String {
    let mut profile = String::from(
        r#"
(version 1)
(allow default)
(deny file-write*)
(deny file-read-data (vnode-type REGULAR-FILE))
; Intel-only tools on Apple Silicon need this system runtime before main.
(allow file-read-data (literal "/Library/Apple/usr/libexec/oah/libRosettaRuntime"))
(allow file-read-data file-read*
  (literal (param "TOOL")) (subpath "/System") (subpath "/usr")
  (subpath "/bin") (subpath "/sbin") (subpath "/opt/homebrew")
  (subpath "/private/etc") (subpath "/private/var/db/timezone")
  (subpath "/dev"))
(allow file-write*
  (literal "/dev/null") (literal "/dev/zero") (literal "/dev/tty") (literal "/dev/ptmx")
  (regex #"^/dev/ttys[0-9]+$") (subpath "/dev/fd"))
(allow file-read-data file-read* file-write* (subpath (param "WORKSPACE")))
"#,
    );
    for index in 0..writable {
        profile.push_str(&format!(
            "(allow file-read-data file-read* file-write* (subpath (param \"WRITE{index}\")))\n"
        ));
    }
    profile
}

fn person_pty_command(
    terminal: &PersonTerminal<'_>,
    login_shell: bool,
    scratch: bool,
) -> Result<std::process::Command, String> {
    use std::os::unix::process::CommandExt;
    let tty = tty_of(terminal.master)?;
    let slave = open_tty(&tty)?;
    let profile = if scratch {
        scratch_terminal_profile(terminal.writable.len())
    } else {
        person_terminal_profile(terminal.home, terminal.writable.len())
    };
    let params: Vec<String> = (0..terminal.writable.len())
        .map(|index| format!("WRITE{index}"))
        .collect();
    let mut defines: Vec<(&str, &Path)> = params
        .iter()
        .zip(terminal.writable)
        .map(|(param, root)| (param.as_str(), root.as_path()))
        .collect();
    defines.push(("WORKSPACE", terminal.workspace));
    if scratch {
        defines.push(("TOOL", terminal.shell));
    }
    let input = slave
        .try_clone()
        .map_err(|_| "The terminal could not be opened.".to_owned())?;
    let output = slave
        .try_clone()
        .map_err(|_| "The terminal could not be opened.".to_owned())?;
    let mut command = std::process::Command::new(crate::sandbox::macos::SANDBOX_EXEC);
    command
        .args(crate::sandbox::macos::arguments(&profile, &defines))
        .arg(terminal.shell);
    if login_shell {
        command.arg("-l");
    }
    command
        .current_dir(terminal.workspace)
        .env_clear()
        .envs(terminal.env.iter().map(|(name, value)| (name, value)))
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
                libc::SIGPIPE,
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
            crate::sandbox::macos::set_limits(&[(libc::RLIMIT_CORE, 0)])
        });
    }
    Ok(command)
}

#[cfg(all(test, target_arch = "aarch64"))]
#[test]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
fn scratch_terminal_can_launch_an_intel_tool_when_rosetta_is_installed() {
    use crate::sandbox::macos::{arguments, SANDBOX_EXEC};
    // Never trigger a Rosetta install prompt on a machine without the runtime.
    if !Path::new("/Library/Apple/usr/libexec/oah/libRosettaRuntime").is_file() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().canonicalize().unwrap();
    let tool = Path::new("/usr/bin/arch");
    let out = std::process::Command::new(SANDBOX_EXEC)
        .args(arguments(
            &scratch_terminal_profile(0),
            &[("TOOL", tool), ("WORKSPACE", &workspace)],
        ))
        .arg(tool)
        .args(["-x86_64", "/usr/bin/uname", "-m"])
        .env_clear()
        .env("HOME", &workspace)
        .current_dir(&workspace)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, b"x86_64\n");
}
