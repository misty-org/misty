// The host is a launch agent of its own that starts at login (a Run value on Windows, a systemd user
// service on Linux), not a one-shot job.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::protocol::paths::SessionPaths;

#[cfg(any(all(windows, target_arch = "x86_64"), test))]
#[path = "conpty.rs"]
mod conpty;

pub const LABEL_PREFIX: &str = "com.mistysys.desktop.agents-host.";

pub fn label(paths: &SessionPaths) -> String {
    format!("{LABEL_PREFIX}{}.{}", paths.channel, paths.session)
}

pub fn host_args(paths: &SessionPaths) -> Vec<String> {
    vec![
        "host".to_owned(),
        "--session".to_owned(),
        paths.session.clone(),
        "--channel".to_owned(),
        paths.channel.clone(),
    ]
}

#[cfg(target_os = "macos")]
const LAUNCHCTL: &str = "/bin/launchctl";

#[cfg(target_os = "macos")]
pub fn agent_plist_path(paths: &SessionPaths) -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join("Library/LaunchAgents")
            .join(format!("{}.plist", label(paths)))
    })
}

#[cfg(target_os = "macos")]
pub fn agent_plist(paths: &SessionPaths, program: &Path) -> io::Result<String> {
    let mut plist = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
        "<plist version=\"1.0\">\n<dict>\n",
    ));
    push_key_string(&mut plist, "Label", &label(paths))?;
    plist.push_str("<key>ProgramArguments</key>\n<array>\n");
    push_string(&mut plist, &program.to_string_lossy())?;
    for arg in host_args(paths) {
        push_string(&mut plist, &arg)?;
    }
    plist.push_str("</array>\n");
    if let Some(root) = std::env::var_os("MISTY_DATA_ROOT") {
        plist.push_str("<key>EnvironmentVariables</key>\n<dict>\n");
        push_key_string(&mut plist, "MISTY_DATA_ROOT", &root.to_string_lossy())?;
        plist.push_str("</dict>\n");
    }
    for key in ["StandardInPath", "StandardOutPath", "StandardErrorPath"] {
        push_key_string(&mut plist, key, "/dev/null")?;
    }
    plist.push_str(concat!(
        "<key>RunAtLoad</key>\n<true/>\n",
        "<key>KeepAlive</key>\n<dict>\n<key>SuccessfulExit</key>\n<false/>\n</dict>\n",
        "<key>ThrottleInterval</key>\n<integer>5</integer>\n",
        "<key>AbandonProcessGroup</key>\n<true/>\n",
        "<key>SoftResourceLimits</key>\n<dict>\n<key>NumberOfFiles</key>\n<integer>8192</integer>\n</dict>\n",
        "<key>AssociatedBundleIdentifiers</key>\n<array>\n<string>com.mistysys.desktop</string>\n</array>\n",
    ));
    push_key_string(&mut plist, "ProcessType", "Standard")?;
    plist.push_str("</dict>\n</plist>\n");
    Ok(plist)
}

#[cfg(target_os = "macos")]
#[allow(
    clippy::disallowed_methods,
    reason = "the host's launch agent lives in ~/Library/LaunchAgents, which no grant covers"
)]
pub fn install(paths: &SessionPaths, program: &Path) -> io::Result<()> {
    let path = agent_plist_path(paths).ok_or_else(|| io::Error::other("no home folder"))?;
    let plist = agent_plist(paths, program)?;
    if std::fs::read_to_string(&path).ok().as_deref() == Some(plist.as_str()) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, plist)
}

#[cfg(target_os = "macos")]
#[allow(
    clippy::disallowed_methods,
    reason = "the host's launch agent lives in ~/Library/LaunchAgents, which no grant covers"
)]
pub fn start(paths: &SessionPaths) -> io::Result<()> {
    let path = agent_plist_path(paths).ok_or_else(|| io::Error::other("no home folder"))?;
    let domain = domain();
    let Ok(loaded) = launchctl(&["print", &target(paths)]) else {
        launchctl(&["bootstrap", &domain, &path.to_string_lossy()])?;
        return Ok(());
    };
    if !job_running(&loaded) {
        let _ = launchctl(&["bootout", &target(paths)]);
        launchctl(&["bootstrap", &domain, &path.to_string_lossy()])?;
        return Ok(());
    }
    launchctl(&["kickstart", &target(paths)]).map(|_| ())
}

/// Re-installs the launch agent plist for `program`, boots out any stale job,
/// and starts a fresh instance via `launchctl bootstrap` + `kickstart -k`.
#[cfg(target_os = "macos")]
#[allow(
    clippy::disallowed_methods,
    reason = "restarts Misty's own launch agent plist in ~/Library/LaunchAgents"
)]
pub fn restart(paths: &SessionPaths, program: &Path) -> io::Result<()> {
    install(paths, program)?;
    let path = agent_plist_path(paths).ok_or_else(|| io::Error::other("no home folder"))?;
    let domain = domain();
    let _ = launchctl(&["bootout", &target(paths)]);
    launchctl(&["bootstrap", &domain, &path.to_string_lossy()])?;
    launchctl(&["kickstart", "-k", &target(paths)]).map(|_| ())
}

#[cfg(target_os = "macos")]
pub fn job_running(printed: &str) -> bool {
    printed.lines().any(|line| {
        let line = line.trim();
        line == "state = running"
            || line
                .strip_prefix("pid = ")
                .is_some_and(|pid| pid.trim().parse::<u32>().is_ok_and(|pid| pid > 0))
    })
}

#[cfg(target_os = "macos")]
#[allow(
    clippy::disallowed_methods,
    reason = "the host's launch agent lives in ~/Library/LaunchAgents, which no grant covers"
)]
pub fn uninstall(paths: &SessionPaths) -> io::Result<()> {
    let _ = launchctl(&["bootout", &target(paths)]);
    if let Some(path) = agent_plist_path(paths) {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn domain() -> String {
    let uid = unsafe { libc::getuid() };
    format!("gui/{uid}")
}

#[cfg(target_os = "macos")]
fn target(paths: &SessionPaths) -> String {
    format!("{}/{}", domain(), label(paths))
}

#[cfg(target_os = "macos")]
fn launchctl(args: &[&str]) -> io::Result<String> {
    let output = Command::new(LAUNCHCTL)
        .args(args)
        .stdin(Stdio::null())
        .output()?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(io::Error::other(format!(
            "launchctl {} failed ({}): {}",
            args.first().copied().unwrap_or_default(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

#[cfg(target_os = "macos")]
fn push_key_string(plist: &mut String, key: &str, value: &str) -> io::Result<()> {
    plist.push_str("<key>");
    push_escaped(plist, key)?;
    plist.push_str("</key>\n");
    push_string(plist, value)
}

#[cfg(target_os = "macos")]
fn push_string(plist: &mut String, value: &str) -> io::Result<()> {
    plist.push_str("<string>");
    push_escaped(plist, value)?;
    plist.push_str("</string>\n");
    Ok(())
}

/// Escapes for XML text. Rejects what a plist cannot carry byte-for-byte
/// (control characters other than tab and newline, CR).
#[cfg(target_os = "macos")]
fn push_escaped(plist: &mut String, text: &str) -> io::Result<()> {
    for ch in text.chars() {
        match ch {
            '&' => plist.push_str("&amp;"),
            '<' => plist.push_str("&lt;"),
            '>' => plist.push_str("&gt;"),
            '"' => plist.push_str("&quot;"),
            '\t' | '\n' => plist.push(ch),
            c if (c as u32) < 0x20 || c == '\u{7f}' || c == '\u{fffe}' || c == '\u{ffff}' => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "value contains a control character",
                ));
            }
            c => plist.push(c),
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
const SYSTEMCTL: &str = "/usr/bin/systemctl";

#[cfg(target_os = "linux")]
pub fn unit_name(paths: &SessionPaths) -> String {
    format!("{}.service", label(paths))
}

#[cfg(target_os = "linux")]
pub fn unit_path(paths: &SessionPaths) -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|config| config.join("systemd/user").join(unit_name(paths)))
}

/// `KillMode=process` leaves the host's terminals and runs alone when it hands them to a newer host,
/// as `AbandonProcessGroup` does on macOS.
#[cfg(target_os = "linux")]
pub fn unit(program: &Path, args: &[String]) -> io::Result<String> {
    let mut command = quoted(&program.to_string_lossy())?;
    for arg in args {
        command.push(' ');
        command.push_str(&quoted(arg)?);
    }
    let mut unit = String::from("[Unit]\nDescription=Misty agents host\n\n[Service]\n");
    if let Some(root) = std::env::var_os("MISTY_DATA_ROOT") {
        let root = quoted(&format!("MISTY_DATA_ROOT={}", root.to_string_lossy()))?;
        unit.push_str(&format!("Environment={root}\n"));
    }
    // The colon keeps systemd from reading $ in a path as a variable.
    unit.push_str(&format!("ExecStart=:{command}\n"));
    unit.push_str(concat!(
        "Restart=on-failure\n",
        // Wrong arguments and a computer that was signed out don't fix themselves.
        "RestartPreventExitStatus=2 3\n",
        "RestartSec=5\n",
        "KillMode=process\n",
        "\n[Install]\n",
        "WantedBy=default.target\n",
    ));
    Ok(unit)
}

/// Quotes a value for a unit file. Rejects control characters, which could end its line.
#[cfg(target_os = "linux")]
fn quoted(text: &str) -> io::Result<String> {
    let mut quoted = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' | '\\' => {
                quoted.push('\\');
                quoted.push(ch);
            }
            '%' => quoted.push_str("%%"),
            c if c.is_control() => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "value contains a control character",
                ));
            }
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    Ok(quoted)
}

#[cfg(target_os = "linux")]
pub fn install(paths: &SessionPaths, program: &Path) -> io::Result<()> {
    install_with(paths, program, &host_args(paths))
}

/// Installs the host's service with other arguments, for a computer without the desktop app.
#[cfg(target_os = "linux")]
#[allow(
    clippy::disallowed_methods,
    reason = "the host's service lives in ~/.config/systemd/user, which no grant covers"
)]
pub fn install_with(paths: &SessionPaths, program: &Path, args: &[String]) -> io::Result<()> {
    let path = unit_path(paths).ok_or_else(|| io::Error::other("no home folder"))?;
    let unit = unit(program, args)?;
    if std::fs::read_to_string(&path).ok().as_deref() != Some(unit.as_str()) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, unit)?;
        systemctl(&["daemon-reload"])?;
    }
    systemctl(&["enable", &unit_name(paths)])
}

#[cfg(target_os = "linux")]
pub fn start(paths: &SessionPaths) -> io::Result<()> {
    systemctl(&["start", &unit_name(paths)])
}

#[cfg(target_os = "linux")]
pub fn restart(paths: &SessionPaths, program: &Path) -> io::Result<()> {
    install(paths, program)?;
    systemctl(&["restart", &unit_name(paths)])
}

#[cfg(target_os = "linux")]
#[allow(
    clippy::disallowed_methods,
    reason = "the host's service lives in ~/.config/systemd/user, which no grant covers"
)]
pub fn uninstall(paths: &SessionPaths) -> io::Result<()> {
    let _ = systemctl(&["disable", "--now", &unit_name(paths)]);
    if let Some(path) = unit_path(paths) {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    let _ = systemctl(&["daemon-reload"]);
    Ok(())
}

#[cfg(target_os = "linux")]
fn systemctl(args: &[&str]) -> io::Result<()> {
    let output = Command::new(SYSTEMCTL)
        .arg("--user")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| {
            io::Error::other(format!(
                "Misty keeps its agents host running with systemd, which couldn't be used: {error}"
            ))
        })?;
    if output.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "systemctl {} failed ({}): {}",
            args.first().copied().unwrap_or_default(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
#[cfg(windows)]
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

#[cfg(windows)]
pub fn run_value_name(paths: &SessionPaths) -> String {
    format!("Misty agents host ({}, {})", paths.channel, paths.session)
}

#[cfg(windows)]
pub fn run_command(paths: &SessionPaths, program: &Path) -> String {
    let mut command = format!("\"{}\"", program.display());
    for arg in host_args(paths) {
        command.push(' ');
        command.push_str(&arg);
    }
    command
}

#[cfg(windows)]
fn reg(args: &[&str]) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    let status = Command::new("reg.exe")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "reg {} failed ({status})",
            args[0]
        )))
    }
}

#[cfg(windows)]
pub fn install(paths: &SessionPaths, program: &Path) -> io::Result<()> {
    reg(&[
        "add",
        RUN_KEY,
        "/v",
        &run_value_name(paths),
        "/t",
        "REG_SZ",
        "/d",
        &run_command(paths, program),
        "/f",
    ])
}

#[cfg(windows)]
pub fn start_program(paths: &SessionPaths, program: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new(program);
    command
        .args(host_args(paths))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW;
    match command
        .creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
    {
        Ok(_) => Ok(()),
        Err(_) => command.creation_flags(flags).spawn().map(|_| ()),
    }
}

#[cfg(windows)]
pub fn uninstall(paths: &SessionPaths) -> io::Result<()> {
    let _ = reg(&["delete", RUN_KEY, "/v", &run_value_name(paths), "/f"]);
    Ok(())
}

pub const APP_FOLDER_FILE: &str = "app-folder";
#[allow(
    clippy::disallowed_methods,
    reason = "stages the bundled desktop executables in the host's versioned folder"
)]
fn stage_program(folder: &Path, program: &Path) -> io::Result<PathBuf> {
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT_COPY: AtomicUsize = AtomicUsize::new(0);

    let name = program
        .file_name()
        .ok_or_else(|| io::Error::other("the host's program has no name"))?;
    let copy = folder.join(name);
    let wanted = std::fs::read(program)?;
    if !std::fs::symlink_metadata(&copy).is_ok_and(|meta| meta.is_file())
        || std::fs::read(&copy).ok().as_deref() != Some(wanted.as_slice())
    {
        std::fs::create_dir_all(folder)?;
        let staged = folder.join(format!(
            ".{}.{}.{}.new",
            name.to_string_lossy(),
            std::process::id(),
            NEXT_COPY.fetch_add(1, Ordering::Relaxed)
        ));
        // Never overwrite or follow an existing staging path.
        let mut file = std::fs::File::create_new(&staged)?;
        let result = (|| {
            file.write_all(&wanted)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(std::fs::Permissions::from_mode(0o755))?;
            }
            drop(file);
            std::fs::rename(&staged, &copy)
        })();
        if let Err(error) = result {
            let _ = std::fs::remove_file(&staged);
            return Err(error);
        }
    }
    Ok(copy)
}

#[allow(
    clippy::disallowed_methods,
    reason = "copies Misty's own program into Misty's own folder under LOCALAPPDATA, which no grant covers"
)]
pub fn versioned_copy_in(root: &Path, program: &Path, version: &str) -> io::Result<PathBuf> {
    crate::protocol::paths::validate_name(version).map_err(io::Error::other)?;
    let folder = root.join(version);
    let copy = stage_program(&folder, program)?;
    if program.file_name() == Some(std::ffi::OsStr::new("misty-agents.exe")) {
        // The app-local PTY runtime is optional.
        #[cfg(all(windows, target_arch = "x86_64"))]
        if let Some(source) = program.parent() {
            let _ = conpty::install(source, &folder);
        }
    }
    if let Some(source) = program.parent() {
        std::fs::write(
            folder.join(APP_FOLDER_FILE),
            source.to_string_lossy().as_bytes(),
        )?;
    }
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            if entry.file_name() != std::ffi::OsStr::new(version)
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    Ok(copy)
}

#[cfg(windows)]
pub fn versioned_copy(program: &Path, version: &str) -> io::Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("LOCALAPPDATA isn't set"))?;
    versioned_copy_in(&local.join("Misty").join("host"), program, version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> SessionPaths {
        SessionPaths::new(Path::new("/Users/me/.misty"), "rel", "a-0123456789abcdef").unwrap()
    }

    #[test]
    #[allow(clippy::disallowed_methods, reason = "a test's own temporary folder")]
    fn the_host_runs_from_a_copy_kept_per_version_and_old_copies_go() {
        let root = tempfile::tempdir().unwrap();
        let program = root.path().join("misty-agents");
        std::fs::write(&program, b"version one").unwrap();
        let copies = root.path().join("host");
        let first = versioned_copy_in(&copies, &program, "0.1.0").unwrap();
        assert_eq!(first, copies.join("0.1.0").join("misty-agents"));
        assert_eq!(std::fs::read(&first).unwrap(), b"version one");
        assert_eq!(
            std::fs::read_to_string(copies.join("0.1.0").join(APP_FOLDER_FILE)).unwrap(),
            root.path().to_string_lossy()
        );
        std::fs::write(&program, b"version two").unwrap();
        let second = versioned_copy_in(&copies, &program, "0.2.0").unwrap();
        assert_eq!(std::fs::read(&second).unwrap(), b"version two");
        assert!(!copies.join("0.1.0").exists());
        std::fs::write(&second, b"tampered").unwrap();
        versioned_copy_in(&copies, &program, "0.2.0").unwrap();
        assert_eq!(std::fs::read(&second).unwrap(), b"version two");
        assert!(versioned_copy_in(&copies, &program, "../x").is_err());
    }

    #[test]
    fn the_label_names_the_channel_and_session() {
        assert_eq!(
            label(&paths()),
            "com.mistysys.desktop.agents-host.rel.a-0123456789abcdef"
        );
        assert_eq!(
            host_args(&paths()),
            [
                "host",
                "--session",
                "a-0123456789abcdef",
                "--channel",
                "rel"
            ]
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_launch_agent_starts_at_login_and_restarts_on_crash() {
        let plist = agent_plist(
            &paths(),
            Path::new("/Applications/Misty.app/Contents/MacOS/misty-agents"),
        )
        .unwrap();
        assert!(plist
            .contains("<string>com.mistysys.desktop.agents-host.rel.a-0123456789abcdef</string>"));
        assert!(plist.contains("<string>/Applications/Misty.app/Contents/MacOS/misty-agents</string>\n<string>host</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>\n<true/>"));
        assert!(plist.contains(
            "<key>KeepAlive</key>\n<dict>\n<key>SuccessfulExit</key>\n<false/>\n</dict>"
        ));
        assert!(plist.contains("<key>ThrottleInterval</key>\n<integer>5</integer>"));
        assert!(plist.contains("<key>AbandonProcessGroup</key>\n<true/>"));
        assert!(plist.contains("<string>com.mistysys.desktop</string>"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_service_starts_at_login_restarts_on_failure_and_leaves_what_it_handed_over() {
        let program = Path::new("/opt/My $Apps/100%/misty-agents");
        let unit = unit(program, &host_args(&paths())).unwrap();
        assert!(unit.contains(concat!(
            "ExecStart=:\"/opt/My $Apps/100%%/misty-agents\" \"host\" ",
            "\"--session\" \"a-0123456789abcdef\" \"--channel\" \"rel\"\n"
        )));
        assert!(unit.contains("\nRestart=on-failure\n"));
        assert!(unit.contains("\nKillMode=process\n"));
        assert!(unit.contains("\nWantedBy=default.target\n"));
        assert!(unit_path(&paths()).unwrap().ends_with(
            "systemd/user/com.mistysys.desktop.agents-host.rel.a-0123456789abcdef.service"
        ));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn service_text_is_quoted_and_control_characters_refused() {
        assert_eq!(quoted("a\"b\\c").unwrap(), "\"a\\\"b\\\\c\"");
        assert!(quoted("a\nExecStartPre=/bin/x").is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_running_host_is_never_booted_out_to_take_a_new_plist() {
        assert!(job_running(
            "gui/501/x = {\n\tstate = running\n\tpid = 4242\n}"
        ));
        assert!(job_running("\tpid = 4242\n"));
        assert!(!job_running(
            "gui/501/x = {\n\tstate = not running\n\tlast exit code = 0\n}"
        ));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn plist_text_is_escaped_and_control_characters_refused() {
        let mut out = String::new();
        push_escaped(&mut out, "a&b<c>\"").unwrap();
        assert_eq!(out, "a&amp;b&lt;c&gt;&quot;");
        assert!(push_escaped(&mut String::new(), "a\rb").is_err());
    }
}
