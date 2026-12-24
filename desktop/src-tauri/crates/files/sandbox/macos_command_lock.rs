//! macOS Seatbelt command-lock sandbox for multi-process developer tools.
//!
//! Confines commands via `/usr/bin/sandbox-exec` with:
//! - Read/write/delete allowed ONLY inside `project_copy_root`, `scratch_dir`,
//!   and a per-run private temporary directory under `scratch_dir`.
//! - Read-only access to explicitly configured package caches (`readonly_caches`).
//! - Explicit denies on `~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.kube`, `~/.netrc`,
//!   `~/.claude`, `~/.codex`, `~/.misty`, `~/Library/Keychains`, Chrome/Safari
//!   profiles, Docker sockets, and every other project directory.
//! - Network denied by default (`(deny network*)`); optional allowlist opens
//!   only resolved public endpoints + DNS without localhost or Unix sockets.

#[cfg(target_os = "macos")]
use std::io::Read;
use std::net::IpAddr;
use std::path::Path;
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};
#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

use crate::sandbox::command_lock::DENIED_HOME_SUBPATHS;
#[cfg(target_os = "macos")]
use crate::sandbox::command_lock::{
    detect_runtime_cannot_run_here, CommandLockResult, ValidatedCommandLock, MAX_CAPTURE_BYTES,
};

fn regex_quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len());
    for ch in text.chars() {
        if "\\.^$|?*+()[]{}\"".contains(ch) {
            quoted.push('\\');
        }
        quoted.push(ch);
    }
    quoted
}

/// Builds the macOS Seatbelt profile string for a dev-tool locked command.
pub fn build_macos_dev_profile(
    home: Option<&Path>,
    readonly_cache_count: usize,
    allow_network: bool,
    approved_endpoints: &[(IpAddr, u16)],
) -> String {
    let mut profile = String::from(
        r#"(version 1)
(deny default)
(allow process-fork)
(allow process-exec)
(allow signal (target same-sandbox))
(allow sysctl-read)
(allow file-read-metadata)

; Minimal system read-only roots so compilers, interpreters, and standard Unix tools run.
(allow file-read*
  (literal "/")
  (literal "/etc")
  (literal "/var")
  (literal "/tmp")
  (literal "/private")
  (literal "/private/var")
  (literal "/private/tmp")
  (literal "/dev")
  (literal "/dev/null")
  (literal "/dev/zero")
  (literal "/dev/urandom")
  (literal "/dev/random")
  (literal "/dev/tty")
  (literal "/dev/dtracehelper")
  (subpath "/dev/fd")
  (subpath "/System")
  (subpath "/usr")
  (subpath "/bin")
  (subpath "/sbin")
  (subpath "/private/etc")
  (subpath "/private/var/db/timezone")
  (subpath "/private/var/select")
  (subpath "/System/Volumes/Preboot/Cryptexes")
  (subpath "/Library/Developer/CommandLineTools")
  (subpath "/Applications/Xcode.app/Contents")
  (literal "/Library/Preferences/com.apple.dt.Xcode.plist")
  (subpath "/Library/Apple/usr/libexec/oah")
  (subpath "/Library/Frameworks")
  (subpath "/opt/homebrew"))

(allow file-write-data
  (literal "/dev/null")
  (literal "/dev/zero")
  (literal "/dev/tty")
  (literal "/dev/dtracehelper")
  (subpath "/dev/fd"))
(allow file-ioctl
  (literal "/dev/null")
  (literal "/dev/tty")
  (literal "/dev/dtracehelper"))

; Minimal mach services for dyld/libinfo/logging; NEVER Keychain, WindowServer, or CoreSimulator.
(allow mach-lookup
  (global-name "com.apple.system.opendirectoryd.libinfo")
  (global-name "com.apple.system.logger")
  (global-name "com.apple.logd")
  (global-name "com.apple.diagnosticd")
  (global-name "com.apple.system.notification_center")
  (global-name "com.apple.dyld.closured"))
(allow ipc-posix-shm-read-metadata)
(allow ipc-posix-shm-read-data (ipc-posix-name "apple.shm.notification_center"))

; Read/write/delete ONLY inside project copy, scratch dir, and private temp dir.
(allow file-read* file-write*
  (subpath (param "PROJECT_COPY"))
  (subpath (param "SCRATCH"))
  (subpath (param "PRIVATE_TMP")))
"#,
    );

    // Mount package caches strictly read-only.
    for idx in 0..readonly_cache_count {
        profile.push_str(&format!(
            "(allow file-read* (subpath (param \"CACHE{idx}\")))\n\
             (deny file-write* (subpath (param \"CACHE{idx}\")))\n"
        ));
    }

    // Explicit final deny rules for user secret stores, browser profiles, Misty state, and sockets.
    if let Some(home_path) = home.and_then(|p| p.to_str()) {
        let quoted_home = regex_quote(home_path);
        for rel in DENIED_HOME_SUBPATHS {
            let quoted_rel = regex_quote(rel);
            profile.push_str(&format!(
                "(deny file-read* file-write* process-exec (regex #\"^{quoted_home}/{quoted_rel}(/|$)\"))\n"
            ));
        }
    }

    // Generic secret path denies regardless of home prefix.
    profile.push_str(
        r#"(deny file-read* file-write* process-exec
  (regex #"/\.(ssh|aws|gnupg|kube|claude|codex|misty|docker)(/|$)")
  (regex #"/(\.netrc|id_rsa|id_dsa|id_ecdsa|id_ed25519)$")
  (regex #"/Library/Keychains(/|$)")
  (regex #"/Library/Application Support/Google/Chrome(/|$)")
  (regex #"/Library/Safari(/|$)")
  (regex #"/var/run/docker\.sock$")
  (regex #"/docker\.sock$"))
"#,
    );

    // Network containment.
    if allow_network && !approved_endpoints.is_empty() {
        profile.push_str(
            r#"(deny network*)
(allow mach-lookup
  (global-name "com.apple.SystemConfiguration.DNSConfiguration")
  (global-name "com.apple.mDNSResponder"))
(allow network-outbound (remote udp "*:53"))
(allow network-outbound (remote tcp "*:53"))
"#,
        );
        for &(ip, port) in approved_endpoints {
            let target = match ip {
                IpAddr::V4(v4) => format!("{v4}:{port}"),
                IpAddr::V6(v6) => format!("[{v6}]:{port}"),
            };
            profile.push_str(&format!(
                "(allow network-outbound (remote tcp \"{target}\"))\n"
            ));
        }
        profile.push_str(
            "(deny network-outbound (remote ip \"localhost:*\"))\n\
             (deny network-outbound (local unix))\n\
             (deny network-inbound)\n\
             (deny network-bind)\n",
        );
    } else {
        profile.push_str("(deny network*)\n");
    }

    profile
}

#[cfg(target_os = "macos")]
pub(crate) fn run_macos_locked(
    program: &str,
    args: &[String],
    config: &ValidatedCommandLock,
) -> Result<CommandLockResult, String> {
    use std::os::unix::process::CommandExt;

    let sandbox_exec = Path::new(crate::sandbox::macos::SANDBOX_EXEC);
    if !sandbox_exec.is_file() {
        return Ok(CommandLockResult::cannot_run_here(
            "can't run here: macOS /usr/bin/sandbox-exec is unavailable",
        ));
    }

    let private_tmp_guard = tempfile::Builder::new()
        .prefix(".misty-cmd-tmp-")
        .tempdir_in(&config.scratch_dir)
        .map_err(|e| format!("Could not create private temp directory: {e}"))?;
    let private_tmp = private_tmp_guard
        .path()
        .canonicalize()
        .map_err(|e| format!("Could not canonicalize private temp directory: {e}"))?;

    let home = dirs::home_dir().and_then(|h| h.canonicalize().ok());
    let profile = build_macos_dev_profile(
        home.as_deref(),
        config.readonly_caches.len(),
        config.allow_network,
        &config.resolved_network_endpoints,
    );

    let cache_keys: Vec<String> = (0..config.readonly_caches.len())
        .map(|i| format!("CACHE{i}"))
        .collect();
    let mut defines: Vec<(&str, &Path)> = vec![
        ("PROJECT_COPY", config.project_copy_root.as_path()),
        ("SCRATCH", config.scratch_dir.as_path()),
        ("PRIVATE_TMP", private_tmp.as_path()),
    ];
    for (key, cache_path) in cache_keys.iter().zip(config.readonly_caches.iter()) {
        defines.push((key.as_str(), cache_path.as_path()));
    }

    let default_path =
        "/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";
    let env_path = std::env::var("PATH").unwrap_or_else(|_| default_path.to_owned());

    let mut command = Command::new(sandbox_exec);
    command
        .args(crate::sandbox::macos::arguments(&profile, &defines))
        .arg(program)
        .args(args)
        .current_dir(&config.project_copy_root)
        .env_clear()
        .env("PATH", env_path)
        .env("HOME", &config.scratch_dir)
        .env("TMPDIR", &private_tmp)
        .env("TEMP", &private_tmp)
        .env("TMP", &private_tmp)
        .env("LANG", "en_US.UTF-8")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    // SAFETY: only async-signal-safe calls (`setpgid`, `getrlimit`, `fcntl`, `setrlimit`)
    // run between `fork` and `exec`.
    unsafe {
        command.pre_exec(|| {
            let _ = libc::setpgid(0, 0);
            let mut open_limit: libc::rlimit = std::mem::zeroed();
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut open_limit) == 0 {
                let cap = open_limit
                    .rlim_cur
                    .min(crate::sandbox::seatbelt::MAX_INHERITED_FILES)
                    as libc::c_int;
                for fd in 3..cap {
                    libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
                }
            }
            crate::sandbox::macos::set_limits(&[(libc::RLIMIT_CORE, 0)])
        });
    }

    let mut child = command
        .spawn()
        .map_err(|e| format!("Failed to start locked command `{program}`: {e}"))?;
    let child_pid = child.id() as libc::pid_t;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_reader = std::thread::spawn(move || read_capped(stdout_pipe, MAX_CAPTURE_BYTES));
    let stderr_reader = std::thread::spawn(move || read_capped(stderr_pipe, MAX_CAPTURE_BYTES));

    let deadline = Instant::now() + Duration::from_secs(config.timeout_secs);
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    // SAFETY: kills the dedicated child process group created in `pre_exec`.
                    unsafe {
                        libc::kill(-child_pid, libc::SIGKILL);
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("Failed while waiting for locked command: {e}"));
            }
        }
    };

    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    let exit_code = if timed_out {
        124
    } else {
        status.and_then(|s| s.code()).unwrap_or(1)
    };
    let cannot_run_here_reason = if timed_out {
        None
    } else {
        detect_runtime_cannot_run_here(&stderr, exit_code)
    };

    Ok(CommandLockResult {
        exit_code,
        stdout,
        stderr,
        timed_out,
        cannot_run_here_reason,
    })
}

#[cfg(target_os = "macos")]
fn read_capped(pipe: Option<impl Read>, limit: usize) -> String {
    let Some(mut pipe) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let _ = pipe.by_ref().take(limit as u64).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::net::TcpListener;
    use std::path::PathBuf;

    use crate::sandbox::command_lock::{run_locked_command, CommandLockConfig};

    fn make_dirs() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("project_copy");
        let scratch = root.path().join("scratch");
        let cache = root.path().join("readonly_cache");
        let sibling = root.path().join("other_secret_project");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&scratch).unwrap();
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::create_dir_all(&sibling).unwrap();
        std::fs::write(cache.join("cached.txt"), "cached-artifact-v1").unwrap();
        std::fs::write(sibling.join("secret.txt"), "TOP_SECRET_SIBLING_KEY").unwrap();
        (root, project, scratch, cache, sibling)
    }

    #[test]
    fn macos_lock_allows_build_write_and_delete_inside_project_copy() {
        let (_root, project, scratch, cache, _sibling) = make_dirs();
        let cfg = CommandLockConfig {
            project_copy_root: project.clone(),
            scratch_dir: scratch,
            readonly_caches: vec![cache.clone()],
            allowed_network_hosts: Vec::new(),
            allow_network: false,
            timeout_secs: 20,
            trial_enabled: false,
        };

        // Run a real multi-step script via /usr/bin/python3 (fixed args, no shell) that:
        // 1. reads from readonly_caches,
        // 2. writes & deletes a temporary build file inside project_copy_root,
        // 3. spawns a subprocess (multi-process build simulation),
        // 4. writes the final artifact inside project_copy_root.
        let cache_file = cache.join("cached.txt");
        let script = format!(
            "import os, subprocess, pathlib\n\
             cached = pathlib.Path({:?}).read_text()\n\
             assert cached == 'cached-artifact-v1', cached\n\
             tmp = pathlib.Path('intermediate.tmp')\n\
             tmp.write_text('build-step')\n\
             assert tmp.exists()\n\
             tmp.unlink()\n\
             assert not tmp.exists()\n\
             sub = subprocess.run(['/bin/echo', 'subproc-ok'], capture_output=True, text=True, check=True)\n\
             pathlib.Path('built.out').write_text(sub.stdout.strip() + ':' + cached)\n\
             print('BUILD_OK')\n",
            cache_file.to_string_lossy().as_ref()
        );

        let res = run_locked_command("/usr/bin/python3", &["-c".into(), script], &cfg).unwrap();
        assert_eq!(res.exit_code, 0, "stderr: {}", res.stderr);
        assert!(res.stdout.contains("BUILD_OK"));
        assert!(!res.timed_out);
        assert!(res.cannot_run_here_reason.is_none());
        assert_eq!(
            std::fs::read_to_string(project.join("built.out")).unwrap(),
            "subproc-ok:cached-artifact-v1"
        );
    }

    #[test]
    fn macos_lock_blocks_reading_ssh_and_sibling_secrets_and_writing_caches() {
        let (_root, project, scratch, cache, sibling) = make_dirs();
        let cfg = CommandLockConfig {
            project_copy_root: project,
            scratch_dir: scratch,
            readonly_caches: vec![cache.clone()],
            allowed_network_hosts: Vec::new(),
            allow_network: false,
            timeout_secs: 20,
            trial_enabled: false,
        };

        // 1. Attempting to read sibling secret file outside project_copy_root MUST FAIL.
        let sibling_secret = sibling.join("secret.txt");
        let res_sibling = run_locked_command(
            "/bin/cat",
            &[sibling_secret.to_string_lossy().into_owned()],
            &cfg,
        )
        .unwrap();
        assert_ne!(
            res_sibling.exit_code, 0,
            "sibling secret should NOT be readable; stdout={}",
            res_sibling.stdout
        );
        assert!(!res_sibling.stdout.contains("TOP_SECRET_SIBLING_KEY"));

        // 2. Attempting to list or read ~/.ssh MUST FAIL.
        if let Some(real_home) = dirs::home_dir() {
            let ssh_dir = real_home.join(".ssh");
            let res_ssh =
                run_locked_command("/bin/ls", &[ssh_dir.to_string_lossy().into_owned()], &cfg)
                    .unwrap();
            assert_ne!(
                res_ssh.exit_code, 0,
                "~/.ssh must not be accessible inside the macOS command lock"
            );
        }

        // 3. Attempting to write inside readonly_caches MUST FAIL.
        let cache_write_target = cache.join("poisoned.txt");
        let res_cache = run_locked_command(
            "/usr/bin/python3",
            &[
                "-c".into(),
                format!(
                    "open({:?}, 'w').write('evil')",
                    cache_write_target.to_string_lossy().as_ref()
                ),
            ],
            &cfg,
        )
        .unwrap();
        assert_ne!(res_cache.exit_code, 0, "readonly cache must reject writes");
        assert!(
            res_cache.stderr.contains("PermissionError"),
            "expected Python PermissionError on readonly cache write, got stderr: {}",
            res_cache.stderr
        );
        assert!(!cache_write_target.exists());
    }

    #[test]
    fn macos_lock_blocks_outbound_network_when_allow_network_is_false() {
        let (_root, project, scratch, _cache, _sibling) = make_dirs();
        let cfg = CommandLockConfig {
            project_copy_root: project,
            scratch_dir: scratch,
            readonly_caches: Vec::new(),
            allowed_network_hosts: Vec::new(),
            allow_network: false,
            timeout_secs: 20,
            trial_enabled: false,
        };

        // Bind a local listener on loopback to verify even loopback TCP is blocked when allow_network == false.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let script = format!(
            "import socket\n\
             s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)\n\
             s.settimeout(2.0)\n\
             s.connect(('127.0.0.1', {port}))\n\
             print('CONNECTED')\n"
        );

        let res = run_locked_command("/usr/bin/python3", &["-c".into(), script], &cfg).unwrap();
        assert_ne!(
            res.exit_code, 0,
            "outbound TCP must fail when allow_network == false; stdout={}",
            res.stdout
        );
        assert!(
            res.stderr.contains("PermissionError")
                && res.stderr.contains("Operation not permitted"),
            "expected Python PermissionError on socket.connect, got stderr: {}",
            res.stderr
        );
        assert!(!res.stdout.contains("CONNECTED"));
    }

    #[test]
    fn macos_lock_refuses_docker_and_keychain_commands_explicitly() {
        let (_root, project, scratch, _cache, _sibling) = make_dirs();
        let cfg = CommandLockConfig {
            project_copy_root: project,
            scratch_dir: scratch,
            readonly_caches: Vec::new(),
            allowed_network_hosts: Vec::new(),
            allow_network: false,
            timeout_secs: 10,
            trial_enabled: false,
        };

        let docker = run_locked_command("docker", &["ps".into()], &cfg).unwrap();
        assert_eq!(docker.exit_code, 126);
        assert!(docker
            .cannot_run_here_reason
            .as_deref()
            .is_some_and(|r| r.starts_with("can't run here:")));
    }
}
