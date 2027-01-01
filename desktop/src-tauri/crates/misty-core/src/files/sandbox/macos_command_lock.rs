//! macOS Seatbelt command-lock sandbox for multi-process developer tools.
//!
//! Confines commands via `/usr/bin/sandbox-exec` with:
//! - Read/write/delete allowed ONLY inside `project_copy_root`, `scratch_dir`,
//!   and a per-run private temporary directory under `scratch_dir`.
//! - Read-only access to explicitly configured package caches (`readonly_caches`).
//! - Explicit denies on `~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.kube`, `~/.netrc`,
//!   `~/.claude`, `~/.codex`, `~/.misty`, `~/Library/Keychains`, Chrome/Safari
//!   profiles, Docker sockets, and every other project directory.
//! - Network denied (`(deny network*)`); a command that may reach some hosts gets
//!   one port on this computer, where `doorway` lets only those hosts through.

use std::path::Path;
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};

use crate::files::sandbox::command_lock::DENIED_HOME_SUBPATHS;
#[cfg(target_os = "macos")]
use crate::files::sandbox::command_lock::{
    detect_runtime_cannot_run_here, CommandLockResult, Talk, ValidatedCommandLock,
};
#[cfg(target_os = "macos")]
use crate::files::sandbox::doorway::{dial_public, env_for, Doorway};
#[cfg(target_os = "macos")]
use crate::files::sandbox::macos_marks::{Marks, RULES as MARK_RULES};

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
    doorway: Option<u16>,
    asks_apple_for_trust: bool,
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

"#,
    );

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

    // The last matching rule wins, and the folders below come after the ones that close secret places: a project may
    // have a `.claude` folder of its own, and a Bot's job folder is in `~/.misty`. They were checked against the
    // person's own secret places before they got here.
    profile.push_str(
        r#"
; Read/write/delete ONLY inside project copy, scratch dir, and private temp dir, and run the project's own programs.
(allow file-read* file-write* process-exec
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

    // The operating system only knows ports, so what a command may reach is behind the one that is open.
    profile.push_str("(deny network*)\n");
    if let Some(port) = doorway {
        profile.push_str(&format!(
            "(allow network-outbound (remote tcp \"localhost:{port}\"))\n"
        ));
        if asks_apple_for_trust {
            profile.push_str("(allow mach-lookup (global-name \"com.apple.trustd.agent\"))\n");
        }
    }
    #[cfg(target_os = "macos")]
    profile.push_str(MARK_RULES);

    profile
}

/// Go lets macOS check certificates, and what checks them can be made to fetch an address of its own. So only the two
/// Go commands that fetch modules and run nothing of the project may ask it. A program that the command could have
/// put there itself is not Go, whatever its name says.
#[cfg(target_os = "macos")]
fn fetches_go_modules(program: &str, args: &[String], its_own: &[&Path]) -> bool {
    let program = Path::new(program);
    let is_go = program == Path::new("go")
        || (program.is_absolute()
            && program.file_name().is_some_and(|name| name == "go")
            && program
                .canonicalize()
                .is_ok_and(|real| !its_own.iter().any(|folder| real.starts_with(folder))));
    is_go
        && args
            .first()
            .is_some_and(|first| first == "mod" || first == "get")
}

/// Where Apple's developer tools can be, in the order macOS looks. The profile opens both for reading.
#[cfg(target_os = "macos")]
const DEVELOPER_FOLDERS: [&str; 2] = [
    "/Applications/Xcode.app/Contents/Developer",
    "/Library/Developer/CommandLineTools",
];

/// `git`, `cc`, `make` and `python3` in `/usr/bin` only look up the real program. In the lock they can't keep what they
/// found, so each call would take a second and warn about it. The real ones go right before them, with the same settings.
#[cfg(target_os = "macos")]
fn developer_tools(path: &str, developer: Option<&Path>) -> (String, Vec<(&'static str, String)>) {
    let Some(developer) = developer else {
        return (path.to_owned(), Vec::new());
    };
    let folders: Vec<String> = ["Toolchains/XcodeDefault.xctoolchain/usr/bin", "usr/bin"]
        .map(|folder| developer.join(folder))
        .into_iter()
        .filter(|folder| folder.is_dir())
        .map(|folder| folder.to_string_lossy().into_owned())
        .collect();
    let mut places = Vec::new();
    for place in path.split(':') {
        if place == "/usr/bin" {
            places.extend(folders.iter().map(String::as_str));
        }
        places.push(place);
    }
    let mut env = vec![("DEVELOPER_DIR", developer.to_string_lossy().into_owned())];
    let kit = [
        "Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk",
        "SDKs/MacOSX.sdk",
    ]
    .map(|folder| developer.join(folder))
    .into_iter()
    .find(|folder| folder.is_dir());
    if let Some(kit) = kit {
        env.push(("SDKROOT", kit.to_string_lossy().into_owned()));
    }
    (places.join(":"), env)
}

/// The tools the person chose with `xcode-select`, or the ones macOS would take.
#[cfg(target_os = "macos")]
fn chosen_developer_folder() -> Option<&'static Path> {
    let chosen = std::fs::read_link("/var/db/xcode_select_link").ok();
    let there = |folder: &&&str| Path::new(folder).join("usr/bin/git").is_file();
    DEVELOPER_FOLDERS
        .iter()
        .filter(there)
        .find(|folder| chosen.as_deref() == Some(Path::new(folder)))
        .or_else(|| DEVELOPER_FOLDERS.iter().find(there))
        .map(Path::new)
}

#[cfg(target_os = "macos")]
pub(crate) fn run_macos_locked(
    program: &str,
    args: &[String],
    config: &ValidatedCommandLock,
    stopped: &std::sync::atomic::AtomicBool,
    talk: Option<Talk>,
) -> Result<CommandLockResult, String> {
    let doorway = (!config.network_hosts.is_empty())
        .then(|| Doorway::open(&config.network_hosts, dial_public))
        .transpose()?;
    run_behind(program, args, config, stopped, talk, doorway.as_ref())
}

#[cfg(target_os = "macos")]
fn run_behind(
    program: &str,
    args: &[String],
    config: &ValidatedCommandLock,
    stopped: &std::sync::atomic::AtomicBool,
    talk: Option<Talk>,
    doorway: Option<&Doorway>,
) -> Result<CommandLockResult, String> {
    use std::os::unix::process::CommandExt;

    let sandbox_exec = Path::new(crate::files::sandbox::macos::SANDBOX_EXEC);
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

    let marks = Marks::new().map_err(|e| format!("Could not mark this command: {e}"))?;
    let (open, closed) = (marks.open(), marks.closed());

    let home = dirs::home_dir().and_then(|h| h.canonicalize().ok());
    let profile = build_macos_dev_profile(
        home.as_deref(),
        config.readonly_caches.len(),
        doorway.map(Doorway::port),
        fetches_go_modules(
            program,
            args,
            &[&config.project_copy_root, &config.scratch_dir],
        ),
    );

    let cache_keys: Vec<String> = (0..config.readonly_caches.len())
        .map(|i| format!("CACHE{i}"))
        .collect();
    let mut defines: Vec<(&str, &Path)> = vec![
        ("PROJECT_COPY", config.project_copy_root.as_path()),
        ("SCRATCH", config.scratch_dir.as_path()),
        ("PRIVATE_TMP", private_tmp.as_path()),
        ("MARK_OPEN", open.as_path()),
        ("MARK_CLOSED", closed.as_path()),
    ];
    for (key, cache_path) in cache_keys.iter().zip(config.readonly_caches.iter()) {
        defines.push((key.as_str(), cache_path.as_path()));
    }

    let default_path =
        "/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";
    let env_path = std::env::var("PATH").unwrap_or_else(|_| default_path.to_owned());
    let (env_path, developer) = developer_tools(&env_path, chosen_developer_folder());

    let mut command = Command::new(sandbox_exec);
    command
        .args(crate::files::sandbox::macos::arguments(&profile, &defines))
        .arg(program)
        .args(args)
        .current_dir(&config.work_dir)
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
        .envs(developer)
        .envs(config.env.iter().map(|(name, value)| (name, value)))
        .envs(
            doorway
                .map(|doorway| env_for(doorway.port()))
                .unwrap_or_default(),
        )
        .stdin(if talk.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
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
                    .min(crate::files::sandbox::seatbelt::MAX_INHERITED_FILES)
                    as libc::c_int;
                for fd in 3..cap {
                    libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
                }
            }
            crate::files::sandbox::macos::set_limits(&[(libc::RLIMIT_CORE, 0)])
        });
    }

    let child = command
        .spawn()
        .map_err(|e| format!("Failed to start locked command `{program}`: {e}"))?;
    let ran =
        crate::files::sandbox::captured::wait(child, config.timeout_secs, stopped, talk, || {
            marks.end_all()
        })?;
    let cannot_run_here_reason = (!ran.timed_out)
        .then(|| detect_runtime_cannot_run_here(&ran.stderr, ran.exit_code))
        .flatten();
    Ok(CommandLockResult {
        exit_code: ran.exit_code,
        stdout: ran.stdout,
        stderr: ran.stderr,
        timed_out: ran.timed_out,
        cannot_run_here_reason,
    })
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::net::TcpListener;
    use std::path::PathBuf;

    use crate::files::sandbox::command_lock::{run_locked_command, CommandLockConfig};
    use crate::files::sandbox::doorway::tests::{dial_here, stand_in_host};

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
    fn the_real_developer_tools_go_before_apples_launchers() {
        let root = tempfile::tempdir().unwrap();
        let tools = root.path().join("CommandLineTools");
        std::fs::create_dir_all(tools.join("usr/bin")).unwrap();
        std::fs::create_dir_all(tools.join("SDKs/MacOSX.sdk")).unwrap();
        let (path, env) = super::developer_tools("/opt/homebrew/bin:/usr/bin:/bin", Some(&tools));
        let tools = tools.to_string_lossy();
        assert_eq!(
            path,
            format!("/opt/homebrew/bin:{tools}/usr/bin:/usr/bin:/bin")
        );
        assert_eq!(env[0], ("DEVELOPER_DIR", tools.to_string()));
        assert_eq!(env[1], ("SDKROOT", format!("{tools}/SDKs/MacOSX.sdk")));
        assert_eq!(
            super::developer_tools("/usr/bin", None),
            ("/usr/bin".to_owned(), Vec::new())
        );
    }

    #[test]
    fn git_and_a_c_program_work_in_the_lock_without_a_warning() {
        if super::chosen_developer_folder().is_none() {
            return;
        }
        let (_root, project, scratch, _cache, _sibling) = make_dirs();
        std::fs::write(
            project.join("a.c"),
            "#include <stdio.h>\nint main(void) { puts(\"built\"); return 0; }\n",
        )
        .unwrap();
        let cfg = CommandLockConfig {
            project_copy_root: project,
            work_dir: None,
            scratch_dir: scratch,
            env: Vec::new(),
            readonly_caches: Vec::new(),
            allowed_network_hosts: Vec::new(),
            allow_network: false,
            timeout_secs: 60,
            trial_enabled: false,
        };
        let script = "git --version >/dev/null && cc a.c -o a && ./a".to_owned();
        let ran = run_locked_command("/bin/sh", &["-c".into(), script], &cfg).unwrap();
        assert_eq!(
            (ran.exit_code, ran.stdout.trim()),
            (0, "built"),
            "{}",
            ran.stderr
        );
        assert_eq!(ran.stderr, "");
    }

    #[test]
    fn macos_lock_allows_build_write_and_delete_inside_project_copy() {
        let (_root, project, scratch, cache, _sibling) = make_dirs();
        let cfg = CommandLockConfig {
            project_copy_root: project.clone(),
            work_dir: None,
            scratch_dir: scratch,
            env: Vec::new(),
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
    fn a_program_of_the_project_runs_also_where_bots_work() {
        use std::os::unix::fs::PermissionsExt;
        // A Bot's copy of a project is inside Misty's own folder, which is closed to commands otherwise.
        let (root, _, scratch, _, _) = make_dirs();
        let project = root.path().join(".misty/bots/copy");
        std::fs::create_dir_all(&project).unwrap();
        let program = project.join("check.sh");
        std::fs::write(&program, "#!/bin/sh\necho checked\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let cfg = CommandLockConfig {
            project_copy_root: project,
            work_dir: None,
            scratch_dir: scratch,
            env: Vec::new(),
            readonly_caches: Vec::new(),
            allowed_network_hosts: Vec::new(),
            allow_network: false,
            timeout_secs: 20,
            trial_enabled: false,
        };
        let ran = run_locked_command("./check.sh", &[], &cfg).unwrap();
        assert_eq!(
            (ran.exit_code, ran.stdout.trim()),
            (0, "checked"),
            "{}",
            ran.stderr
        );
    }

    #[test]
    fn macos_lock_blocks_reading_ssh_and_sibling_secrets_and_writing_caches() {
        let (_root, project, scratch, cache, sibling) = make_dirs();
        let cfg = CommandLockConfig {
            project_copy_root: project,
            work_dir: None,
            scratch_dir: scratch,
            env: Vec::new(),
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
            work_dir: None,
            scratch_dir: scratch,
            env: Vec::new(),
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
            work_dir: None,
            scratch_dir: scratch,
            env: Vec::new(),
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

    fn runs(root: &std::path::Path, script: &str, hosts: &[String]) -> super::CommandLockResult {
        let (project, scratch) = (root.join("project_copy"), root.join("scratch"));
        let config = super::ValidatedCommandLock {
            work_dir: project.canonicalize().unwrap(),
            project_copy_root: project.canonicalize().unwrap(),
            scratch_dir: scratch.canonicalize().unwrap(),
            env: Vec::new(),
            readonly_caches: Vec::new(),
            network_hosts: hosts.to_vec(),
            timeout_secs: 20,
            trial_enabled: false,
        };
        let doorway = (!hosts.is_empty()).then(|| super::Doorway::open(hosts, dial_here).unwrap());
        super::run_behind(
            "/bin/sh",
            &["-c".into(), script.into()],
            &config,
            &std::sync::atomic::AtomicBool::new(false),
            None,
            doorway.as_ref(),
        )
        .unwrap()
    }

    #[test]
    fn a_command_reaches_only_the_hosts_it_may() {
        let (root, _project, _scratch, _cache, _sibling) = make_dirs();
        let host = stand_in_host();
        let hosts = [format!("good.example:{host}")];
        let reaches = |script: &str| runs(root.path(), script, &hosts);
        let there = reaches(&format!("curl -sS http://good.example:{host}/hello"));
        assert_eq!(there.stdout, "GET /hello HTTP/1.1", "{}", there.stderr);
        let elsewhere = reaches(&format!("curl -sS http://evil.example:{host}/"));
        assert!(elsewhere.stdout.contains("may not reach evil.example"));
        for script in [
            format!("curl -sS --max-time 5 --noproxy '*' http://127.0.0.1:{host}/"),
            "curl -sS --max-time 5 --noproxy '*' http://1.1.1.1/".to_owned(),
            "/usr/bin/python3 -c 'import socket; socket.socket(socket.AF_INET, socket.SOCK_DGRAM).sendto(b\"x\", (\"1.1.1.1\", 53))'".to_owned(),
        ] {
            let ran = reaches(&script);
            assert_ne!(ran.exit_code, 0, "{script}: {}", ran.stdout);
        }
    }

    #[test]
    fn nothing_a_command_started_outlives_it() {
        let (root, project, _scratch, _cache, _sibling) = make_dirs();
        let began = std::time::Instant::now();
        let ran = runs(root.path(), "(sleep 4; echo late > late) & echo done", &[]);
        assert_eq!(ran.stdout, "done\n");
        assert!(began.elapsed() < std::time::Duration::from_secs(3));
        // One that leaves the command's group and keeps its output open doesn't hold the answer back either.
        let began = std::time::Instant::now();
        let leaves = "/usr/bin/python3 -c 'import os, time\nif os.fork() == 0:\n  os.setsid(); time.sleep(8)' && echo done";
        let ran = runs(root.path(), leaves, &[]);
        assert_eq!(ran.stdout, "done\n", "{}", ran.stderr);
        assert!(began.elapsed() < std::time::Duration::from_secs(6));
        assert!(!project.join("late").exists());
    }

    #[test]
    fn a_program_that_leaves_its_group_is_ended_too() {
        let (root, project, _scratch, _cache, _sibling) = make_dirs();
        // One goes on in a group of its own. The other starts itself again and again, so that no one of it lives long.
        let script = "import os, sys, time\n\
            for quick in (False, True):\n  \
              if os.fork(): continue\n  \
              os.setsid()\n  \
              while True:\n    \
                open('quick' if quick else 'slow', 'a').write('.')\n    \
                if quick and os.fork(): os._exit(0)\n    \
                time.sleep(0.001 if quick else 0.05)\n\
            time.sleep(0.5)\nprint('done')";
        std::fs::write(project.join("leaves.py"), script).unwrap();
        let ran = runs(root.path(), "/usr/bin/python3 leaves.py", &[]);
        assert_eq!(ran.stdout, "done\n", "{}", ran.stderr);
        let sizes =
            || ["slow", "quick"].map(|name| std::fs::metadata(project.join(name)).unwrap().len());
        let then = sizes();
        assert!(then.iter().all(|size| *size > 1), "{then:?}");
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert_eq!(sizes(), then);
    }

    #[test]
    fn a_command_that_says_more_than_is_kept_still_ends() {
        let (root, _project, _scratch, _cache, _sibling) = make_dirs();
        let ran = runs(
            root.path(),
            "head -c 20000000 /dev/zero; echo ended >&2",
            &[],
        );
        assert_eq!((ran.exit_code, ran.stderr.as_str()), (0, "ended\n"));
        assert_eq!(
            ran.stdout.len(),
            super::super::command_lock::MAX_CAPTURE_BYTES
        );
    }

    #[test]
    fn only_go_fetching_modules_asks_apple_about_certificates() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        for folder in ["project", "tools"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
            std::fs::write(root.join(folder).join("go"), "").unwrap();
        }
        let project = root.join("project");
        let asks = |program: &str, args: &[&str]| {
            let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
            super::fetches_go_modules(program, &args, &[&project])
        };
        let at = |path: &str| root.join(path).to_string_lossy().into_owned();
        assert!(asks("go", &["mod", "download"]));
        assert!(asks(&at("tools/go"), &["get", "a.example/b"]));
        assert!(!asks(&at("project/go"), &["mod", "download"]));
        assert!(!asks("./go", &["mod", "download"]));
        assert!(!asks("go", &["run", "."]));
        assert!(!asks("sh", &["mod"]));
        let profile = |port, asks| super::build_macos_dev_profile(None, 0, port, asks);
        assert!(profile(Some(1), true).contains("trustd"));
        assert!(!profile(Some(1), false).contains("trustd"));
        assert!(!profile(None, true).contains("trustd"));
    }
}
