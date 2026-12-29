//! Cross-platform locked command execution sandbox API.
//!
//! Runs developer tools (builds, tests, formatters, linters) confined to a
//! project working copy and scratch directory with read-only caches, denied
//! access to user secrets/other projects, and default-deny networking.
//!
//! Commands that require host integrations incompatible with containment
//! (Docker daemon sockets, Xcode/GUI window server, OS keychain) fail closed
//! with an explicit `cannot_run_here_reason` instead of loosening the lock.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Configuration for running a single command inside the OS command lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandLockConfig {
    pub project_copy_root: PathBuf,
    /// The folder in `project_copy_root` the command starts in, when it isn't that folder itself.
    #[serde(default)]
    pub work_dir: Option<PathBuf>,
    /// Its home folder. It must be one no locked command could have swapped for a link to somewhere else.
    pub scratch_dir: PathBuf,
    /// Set on top of the few variables every locked command gets.
    #[serde(default)]
    pub env: Vec<(String, String)>,
    pub readonly_caches: Vec<PathBuf>,
    pub allowed_network_hosts: Vec<String>,
    pub allow_network: bool,
    pub timeout_secs: u64,
    pub trial_enabled: bool,
}

/// A conversation with a locked program, line by line: what it hears first, and the answer to each line it says.
#[derive(Clone)]
pub struct Talk {
    pub first: String,
    pub answer: Arc<dyn Fn(&str) -> Option<String> + Send + Sync>,
}

/// Active OS confinement backend for locked commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandLockPlatform {
    MacOsSeatbelt,
    LinuxLandlock,
    WindowsTrial,
    Unsupported,
}

/// Outcome of running a locked command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandLockResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub cannot_run_here_reason: Option<String>,
}

impl CommandLockResult {
    pub fn cannot_run_here(reason: impl Into<String>) -> Self {
        Self {
            exit_code: 126,
            stdout: String::new(),
            stderr: String::new(),
            timed_out: false,
            cannot_run_here_reason: Some(reason.into()),
        }
    }
}

/// Maximum bytes captured from stdout or stderr per locked command execution.
pub(crate) const MAX_CAPTURE_BYTES: usize = 8 * 1024 * 1024;

/// The longest a command may take, whatever its caller asks for.
const LONGEST_SECS: u64 = 60 * 60;

/// Default wall-clock timeout if caller passes `0`.
pub(crate) const DEFAULT_TIMEOUT_SECS: u64 = 120;

/// Home-relative sensitive paths that must NEVER be readable or writable inside
/// the command lock (even if accidentally listed in `readonly_caches`).
pub const DENIED_HOME_SUBPATHS: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".kube",
    ".netrc",
    ".claude",
    ".codex",
    ".misty",
    ".docker",
    ".npmrc",
    ".pypirc",
    "Library/Keychains",
    "Library/Application Support/Google/Chrome",
    "Library/Safari",
    ".config/google-chrome",
    ".config/chromium",
    ".mozilla",
];

/// Returns which command-lock platform is active on this machine.
pub fn detect_platform(trial_enabled: bool) -> CommandLockPlatform {
    #[cfg(target_os = "macos")]
    {
        let _ = trial_enabled;
        if Path::new(crate::files::sandbox::macos::SANDBOX_EXEC).is_file() {
            CommandLockPlatform::MacOsSeatbelt
        } else {
            CommandLockPlatform::Unsupported
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = trial_enabled;
        if crate::files::sandbox::linux_command_lock::landlock_abi_version().is_some() {
            CommandLockPlatform::LinuxLandlock
        } else {
            CommandLockPlatform::Unsupported
        }
    }
    #[cfg(windows)]
    {
        if trial_enabled {
            CommandLockPlatform::WindowsTrial
        } else {
            CommandLockPlatform::Unsupported
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        let _ = trial_enabled;
        CommandLockPlatform::Unsupported
    }
}

/// Inspects a command invocation BEFORE launch for host capabilities that
/// intentionally cannot be satisfied inside the command lock.
pub fn detect_cannot_run_here(
    program: &str,
    args: &[String],
    config: &CommandLockConfig,
) -> Option<String> {
    let base = command_basename(program);

    const DOCKER_PROGRAMS: &[&str] = &[
        "docker",
        "docker-compose",
        "podman",
        "podman-compose",
        "colima",
        "nerdctl",
        "limactl",
        "orbctl",
        "minikube",
    ];
    if DOCKER_PROGRAMS.contains(&base.as_str())
        || args.iter().any(|arg| {
            let lower = arg.to_ascii_lowercase();
            lower.contains("docker.sock")
                || lower.contains("podman.sock")
                || lower.contains("containerd.sock")
                || lower.starts_with("unix:///var/run/docker")
        })
    {
        return Some(
            "can't run here: Docker or container daemon socket access is blocked inside the command lock"
                .to_owned(),
        );
    }

    const GUI_AND_XCODE_PROGRAMS: &[&str] = &[
        "xcodebuild",
        "simctl",
        "osascript",
        "screencapture",
        "pbcopy",
        "pbpaste",
        "open",
        "launchctl",
        "ibtool",
        "actool",
        "xctrace",
        "instruments",
        "xdotool",
        "xclip",
        "xsel",
        "wl-copy",
        "wl-paste",
    ];
    if GUI_AND_XCODE_PROGRAMS.contains(&base.as_str())
        || (base == "xcrun"
            && args
                .first()
                .is_some_and(|a| matches!(a.as_str(), "simctl" | "xcodebuild" | "xctrace")))
    {
        return Some(
            "can't run here: Xcode, simulator, or GUI window server access is blocked inside the command lock"
                .to_owned(),
        );
    }

    const KEYCHAIN_AND_SECRET_PROGRAMS: &[&str] = &[
        "security",
        "gpg",
        "gpg2",
        "gpg-agent",
        "ssh",
        "scp",
        "sftp",
        "ssh-add",
        "ssh-agent",
        "ssh-keygen",
        "secret-tool",
        "kwallet-query",
        "cmdkey",
        "vault",
        "op",
    ];
    if KEYCHAIN_AND_SECRET_PROGRAMS.contains(&base.as_str()) {
        return Some(
            "can't run here: OS keychain, SSH agent, or credential store access is blocked inside the command lock"
                .to_owned(),
        );
    }

    if !config.allow_network {
        if let Some(host) = args.iter().find(|arg| {
            let lower = arg.to_ascii_lowercase();
            lower.starts_with("docker://") || lower.contains("/var/run/docker.sock")
        }) {
            return Some(format!(
                "can't run here: container socket `{host}` is unavailable inside the command lock"
            ));
        }
    }

    None
}

/// Inspects non-zero stderr output after a locked command exits to detect
/// indirect attempts to reach Docker, GUI window server, or the OS keychain.
pub fn detect_runtime_cannot_run_here(stderr: &str, exit_code: i32) -> Option<String> {
    if exit_code == 0 {
        return None;
    }
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("docker.sock")
        || lower.contains("cannot connect to the docker daemon")
        || lower.contains("podman.sock")
    {
        return Some(
            "can't run here: command requires the Docker or container daemon socket".to_owned(),
        );
    }
    if lower.contains("windowserver")
        || lower.contains("coresimulator")
        || lower.contains("com.apple.windowserver")
        || lower.contains("cannot open display")
        || lower.contains("xcodebuild: error")
        || lower.contains("requires xcode")
    {
        return Some(
            "can't run here: command requires Xcode or a GUI window server session".to_owned(),
        );
    }
    if lower.contains("errsecinteractionnotallowed")
        || lower.contains("com.apple.securityserver")
        || lower.contains("keychain")
        || lower.contains("secitemcopymatching")
    {
        return Some("can't run here: command requires OS keychain access".to_owned());
    }
    None
}

/// Validates and canonicalizes paths and network allowlist before execution.
#[derive(Debug, Clone)]
pub(crate) struct ValidatedCommandLock {
    pub project_copy_root: PathBuf,
    pub work_dir: PathBuf,
    pub scratch_dir: PathBuf,
    pub env: Vec<(String, String)>,
    pub readonly_caches: Vec<PathBuf>,
    /// The only hosts it may reach. Every one is public.
    pub network_hosts: Vec<String>,
    pub timeout_secs: u64,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub trial_enabled: bool,
}

impl ValidatedCommandLock {
    pub(crate) fn from_config(config: &CommandLockConfig) -> Result<Self, String> {
        let project_copy_root = canonical_dir(&config.project_copy_root, "project_copy_root")?;
        let scratch_dir = canonical_dir(&config.scratch_dir, "scratch_dir")?;
        let work_dir = match &config.work_dir {
            Some(dir) => canonical_dir(dir, "work_dir")?,
            None => project_copy_root.clone(),
        };
        if !work_dir.starts_with(&project_copy_root) {
            return Err("work_dir must be inside project_copy_root.".to_owned());
        }
        let home = dirs::home_dir().and_then(|h| h.canonicalize().ok());

        if let Some(ref home_dir) = home {
            if project_copy_root == *home_dir || scratch_dir == *home_dir {
                return Err(
                    "project_copy_root and scratch_dir cannot be the entire home directory."
                        .to_owned(),
                );
            }
            if overlaps_denied_home_path(&project_copy_root, home_dir)
                || overlaps_denied_home_path(&scratch_dir, home_dir)
            {
                return Err(
                    "project_copy_root and scratch_dir cannot point inside a protected credential directory."
                        .to_owned(),
                );
            }
        }

        let mut readonly_caches = Vec::with_capacity(config.readonly_caches.len());
        for cache in &config.readonly_caches {
            let Ok(canonical) = cache.canonicalize() else {
                continue;
            };
            if !canonical.is_dir() && !canonical.is_file() {
                continue;
            }
            if let Some(ref home_dir) = home {
                if canonical == *home_dir || overlaps_denied_home_path(&canonical, home_dir) {
                    return Err(format!(
                        "Read-only cache `{}` overlaps a denied secret directory.",
                        canonical.display()
                    ));
                }
            }
            if canonical == Path::new("/") {
                return Err("Read-only cache cannot be filesystem root `/`.".to_owned());
            }
            readonly_caches.push(canonical);
        }

        let mut network_hosts = Vec::new();
        if config.allow_network {
            if config.allowed_network_hosts.is_empty() {
                return Err(
                    "allow_network is true, but allowed_network_hosts is empty; specify approved public endpoints."
                        .to_owned(),
                );
            }
            for entry in &config.allowed_network_hosts {
                approved_network_host(entry)?;
                network_hosts.push(entry.clone());
            }
        }

        let timeout_secs = if config.timeout_secs == 0 {
            DEFAULT_TIMEOUT_SECS
        } else {
            config.timeout_secs.min(LONGEST_SECS)
        };

        Ok(Self {
            project_copy_root,
            work_dir,
            scratch_dir,
            env: config.env.clone(),
            readonly_caches,
            network_hosts,
            timeout_secs,
            trial_enabled: config.trial_enabled,
        })
    }
}

/// Validate a fixed executable name/path (never shell interpolation).
pub(crate) fn validate_program_and_args(program: &str, args: &[String]) -> Result<(), String> {
    let trimmed = program.trim();
    if trimmed.is_empty() {
        return Err("Command program cannot be empty.".to_owned());
    }
    if trimmed.starts_with('-') {
        return Err("Command program cannot start with `-`.".to_owned());
    }
    if trimmed.contains('\0') || args.iter().any(|a| a.contains('\0')) {
        return Err("Command arguments cannot contain NUL bytes.".to_owned());
    }
    Ok(())
}

/// The name and the ports of an explicitly allowed outbound network host (`host` or `host:port`).
/// Refuses localhost, private/link-local/metadata IPs, and unix/docker sockets so
/// enabling `allow_network` never opens local proxies or Docker daemons.
/// It looks nothing up: a host that isn't there today must not keep a command from the others.
pub(crate) fn approved_network_host(raw: &str) -> Result<(String, Vec<u16>), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Allowed network host entry cannot be empty.".to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("unix:")
        || lower.contains("docker.sock")
        || lower.contains("podman.sock")
        || lower.contains('/')
    {
        return Err(format!(
            "Network host `{trimmed}` is not an allowed public TCP host."
        ));
    }

    let (host, explicit_port) = split_host_and_port(trimmed)?;
    let host_lower = host.trim_end_matches('.').to_ascii_lowercase();
    if is_disallowed_network_hostname(&host_lower) {
        return Err(format!(
            "Private, loopback, or metadata host `{host}` is forbidden inside the command lock."
        ));
    }

    let ports: Vec<u16> = match explicit_port {
        Some(port) => vec![port],
        None => vec![443, 80],
    };

    if let Ok(ip) = host_lower.parse::<IpAddr>() {
        if is_private_or_reserved_ip(ip) {
            return Err(format!(
                "Private or reserved IP `{ip}` is forbidden inside the command lock."
            ));
        }
    }
    Ok((host_lower, ports))
}

/// Looks up an allowed host. None of its addresses may be a private one.
pub fn resolve_approved_network_host(raw: &str) -> Result<Vec<(IpAddr, u16)>, String> {
    let (host, ports) = approved_network_host(raw)?;
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(ports.into_iter().map(|port| (ip, port)).collect());
    }
    let addrs: Vec<IpAddr> = (host.as_str(), ports[0])
        .to_socket_addrs()
        .map_err(|e| format!("Could not resolve allowed host `{host}`: {e}"))?
        .map(|sa| sa.ip())
        .collect();
    if addrs.is_empty() {
        return Err(format!("Allowed host `{host}` resolved to no addresses."));
    }
    let mut out = Vec::new();
    for ip in addrs {
        if is_private_or_reserved_ip(ip) {
            return Err(format!(
                "Allowed host `{host}` resolved to private/reserved IP `{ip}` (blocked)."
            ));
        }
        for &port in &ports {
            if !out.contains(&(ip, port)) {
                out.push((ip, port));
            }
        }
    }
    Ok(out)
}

pub(crate) fn split_host_and_port(input: &str) -> Result<(&str, Option<u16>), String> {
    if let Some(rest) = input.strip_prefix('[') {
        let Some((ip, after)) = rest.split_once(']') else {
            return Err(format!("Malformed IPv6 host `{input}`."));
        };
        if after.is_empty() {
            return Ok((ip, None));
        }
        let port_str = after
            .strip_prefix(':')
            .ok_or_else(|| format!("Malformed IPv6 host:port `{input}`."))?;
        let port = port_str
            .parse::<u16>()
            .ok()
            .filter(|&p| p > 0)
            .ok_or_else(|| format!("Invalid port in `{input}`."))?;
        return Ok((ip, Some(port)));
    }
    if let Some((host, port_str)) = input.rsplit_once(':') {
        if !host.contains(':') {
            let port = port_str
                .parse::<u16>()
                .ok()
                .filter(|&p| p > 0)
                .ok_or_else(|| format!("Invalid port in `{input}`."))?;
            return Ok((host, Some(port)));
        }
    }
    Ok((input, None))
}

pub(crate) fn is_disallowed_network_hostname(host_lower: &str) -> bool {
    host_lower.is_empty()
        || host_lower == "localhost"
        || host_lower.ends_with(".localhost")
        || host_lower.ends_with(".local")
        || host_lower.ends_with(".internal")
        || matches!(
            host_lower,
            "metadata.google.internal"
                | "metadata.goog"
                | "instance-data"
                | "metadata.azure.com"
                | "host.docker.internal"
                | "gateway.docker.internal"
        )
}

pub(crate) fn is_private_or_reserved_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_private_v4(v4),
        IpAddr::V6(v6) => is_private_v6(v6),
    }
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0b1100_0000) == 64) // 100.64.0.0/10 CGNAT
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0.0/24
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // 198.18.0.0/15
        || o[0] >= 240
}

fn is_private_v6(ip: Ipv6Addr) -> bool {
    // Forms of a v6 address that lead to a v4 one: written inside, behind NAT64, and 6to4.
    let part = ip.segments();
    let v4 = |high: u16, low: u16| Ipv4Addr::from((u32::from(high) << 16) | u32::from(low));
    if part[..5] == [0; 5] && (part[5] == 0xffff || part[5] == 0) && part[6] != 0 {
        return is_private_v4(v4(part[6], part[7]));
    }
    if part[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return is_private_v4(v4(part[6], part[7]));
    }
    if part[0] == 0x2002 {
        return is_private_v4(v4(part[1], part[2]));
    }
    let seg0 = part[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg0 & 0xfe00) == 0xfc00 // fc00::/7 ULA
        || (seg0 & 0xffc0) == 0xfe80 // fe80::/10 link-local
}

/// A Bot's job folder is among Misty's own data, which is closed to every command. A folder inside one job is the
/// only part of it that opens: `.misty/…/bots/<bot>/<job>/<folder>`.
fn inside_a_job(candidate: &Path, home: &Path) -> bool {
    let Ok(rest) = candidate.strip_prefix(home.join(".misty")) else {
        return false;
    };
    let parts: Vec<_> = rest.components().map(|part| part.as_os_str()).collect();
    parts
        .iter()
        .position(|part| *part == "bots")
        .is_some_and(|at| parts.len() >= at + 4)
}

pub(crate) fn overlaps_denied_home_path(candidate: &Path, home: &Path) -> bool {
    if inside_a_job(candidate, home) {
        return false;
    }
    for rel in DENIED_HOME_SUBPATHS {
        let denied = home.join(rel);
        if candidate.starts_with(&denied) || denied.starts_with(candidate) {
            return true;
        }
    }
    false
}

fn canonical_dir(path: &Path, label: &str) -> Result<PathBuf, String> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(format!("{label} cannot contain `..` path traversal."));
    }
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("{label} `{}` is unavailable: {e}", path.display()))?;
    if !canonical.is_dir() {
        return Err(format!("{label} `{}` must be a directory.", path.display()));
    }
    Ok(canonical)
}

fn command_basename(program: &str) -> String {
    Path::new(program)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(program)
        .trim_end_matches(".exe")
        .to_ascii_lowercase()
}

/// Runs `program` with fixed `args` inside the active OS command lock.
/// Never invokes a shell (`sh -c`) and never falls back to unsandboxed execution.
pub fn run_locked_command(
    program: &str,
    args: &[String],
    config: &CommandLockConfig,
) -> Result<CommandLockResult, String> {
    run_locked_command_until(program, args, config, &AtomicBool::new(false))
}

/// Like [`run_locked_command`], and kills the command with everything it started once `stopped` turns true.
pub fn run_locked_command_until(
    program: &str,
    args: &[String],
    config: &CommandLockConfig,
    stopped: &AtomicBool,
) -> Result<CommandLockResult, String> {
    run_locked(program, args, config, stopped, None)
}

/// Runs a program that is part of Misty and asks for things while it runs. Its output goes to `talk`, not in the result.
pub fn run_locked_talk(
    program: &str,
    args: &[String],
    config: &CommandLockConfig,
    stopped: &AtomicBool,
    talk: Talk,
) -> Result<CommandLockResult, String> {
    run_locked(program, args, config, stopped, Some(talk))
}

fn run_locked(
    program: &str,
    args: &[String],
    config: &CommandLockConfig,
    stopped: &AtomicBool,
    talk: Option<Talk>,
) -> Result<CommandLockResult, String> {
    validate_program_and_args(program, args)?;
    if let Some(reason) = detect_cannot_run_here(program, args, config) {
        return Ok(CommandLockResult::cannot_run_here(reason));
    }

    let validated = ValidatedCommandLock::from_config(config)?;

    #[cfg(target_os = "macos")]
    {
        crate::files::sandbox::macos_command_lock::run_macos_locked(
            program, args, &validated, stopped, talk,
        )
    }
    #[cfg(target_os = "linux")]
    {
        crate::files::sandbox::linux_command_lock::run_linux_locked(
            program, args, &validated, stopped, talk,
        )
    }
    #[cfg(windows)]
    {
        let _ = stopped;
        if talk.is_some() {
            return Ok(CommandLockResult::cannot_run_here(
                "can't run here: scripts don't have a command lock on Windows yet",
            ));
        }
        crate::files::sandbox::windows_command_lock::run_windows_locked(program, args, &validated)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        let _ = (validated, stopped, talk);
        Ok(CommandLockResult::cannot_run_here(
            "can't run here: no supported OS command lock is available on this platform",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_config(dir: &Path) -> CommandLockConfig {
        let project = dir.join("project");
        let scratch = dir.join("scratch");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&scratch).unwrap();
        CommandLockConfig {
            project_copy_root: project,
            work_dir: None,
            scratch_dir: scratch,
            env: Vec::new(),
            readonly_caches: Vec::new(),
            allowed_network_hosts: Vec::new(),
            allow_network: false,
            timeout_secs: 15,
            trial_enabled: false,
        }
    }

    #[test]
    fn detects_docker_xcode_gui_and_keychain_as_cannot_run_here() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = sample_config(tmp.path());

        let docker = detect_cannot_run_here("docker", &["ps".into()], &cfg);
        assert!(docker
            .as_deref()
            .is_some_and(|r| r.starts_with("can't run here:")));

        let xcode = detect_cannot_run_here("xcodebuild", &["-list".into()], &cfg);
        assert!(xcode
            .as_deref()
            .is_some_and(|r| r.starts_with("can't run here:")));

        let simctl = detect_cannot_run_here("xcrun", &["simctl".into(), "list".into()], &cfg);
        assert!(simctl
            .as_deref()
            .is_some_and(|r| r.starts_with("can't run here:")));

        let keychain = detect_cannot_run_here("security", &["find-generic-password".into()], &cfg);
        assert!(keychain
            .as_deref()
            .is_some_and(|r| r.starts_with("can't run here:")));

        let cargo = detect_cannot_run_here("cargo", &["test".into()], &cfg);
        assert!(cargo.is_none());
    }

    #[test]
    fn rejects_private_and_localhost_network_endpoints() {
        assert!(resolve_approved_network_host("localhost:8080").is_err());
        assert!(resolve_approved_network_host("127.0.0.1:443").is_err());
        assert!(resolve_approved_network_host("169.254.169.254").is_err());
        assert!(resolve_approved_network_host("10.0.0.1:443").is_err());
        assert!(resolve_approved_network_host("[::1]:443").is_err());
        assert!(resolve_approved_network_host("unix:///var/run/docker.sock").is_err());
        for private in [
            "127.255.255.1",
            "172.16.0.5",
            "172.31.255.254",
            "192.168.1.10",
            "100.64.0.1",
            "0.0.0.0",
            "::",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
            "::10.0.0.1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::",
        ] {
            assert!(
                is_private_or_reserved_ip(private.parse().unwrap()),
                "{private}"
            );
        }
        assert!(!is_private_or_reserved_ip(
            "2606:4700::1111".parse().unwrap()
        ));
        assert!(!is_private_or_reserved_ip(
            "::ffff:1.1.1.1".parse().unwrap()
        ));
        let public = resolve_approved_network_host("1.1.1.1:443").unwrap();
        assert_eq!(public, vec![("1.1.1.1".parse::<IpAddr>().unwrap(), 443)]);
    }

    #[test]
    fn a_host_that_is_not_there_does_not_stop_a_command() {
        let tmp = tempfile::tempdir().unwrap();
        let mut cfg = sample_config(tmp.path());
        cfg.allow_network = true;
        cfg.allowed_network_hosts = vec!["gone.invalid".into(), "a.example:8443".into()];
        let ready = ValidatedCommandLock::from_config(&cfg).unwrap();
        assert_eq!(ready.network_hosts, cfg.allowed_network_hosts);
        for closed in ["localhost", "10.0.0.1", "unix:///var/run/docker.sock", ""] {
            cfg.allowed_network_hosts = vec!["a.example".into(), closed.into()];
            assert!(ValidatedCommandLock::from_config(&cfg).is_err(), "{closed}");
        }
    }

    #[test]
    fn detects_runtime_cannot_run_here_signals() {
        assert!(detect_runtime_cannot_run_here(
            "Cannot connect to the Docker daemon at unix:///var/run/docker.sock",
            1
        )
        .is_some());
        assert!(detect_runtime_cannot_run_here(
            "SecItemCopyMatching failed: errSecInteractionNotAllowed",
            1
        )
        .is_some());
        assert!(detect_runtime_cannot_run_here("normal build output", 0).is_none());
    }

    #[test]
    fn only_a_folder_inside_one_job_opens_among_mistys_own_data() {
        let home = Path::new("/Users/me");
        let closed = |path: &str| overlaps_denied_home_path(&home.join(path), home);
        assert!(!closed(".misty/1.0/host/bots/bot_1/job_1/repo"));
        assert!(!closed(".misty/1.0/host/bots/bot_1/job_1/home"));
        for path in [
            ".misty",
            ".misty/1.0/host",
            ".misty/1.0/host/bots",
            ".misty/1.0/host/bots/bot_1",
            ".misty/1.0/host/bots/bot_1/job_1",
            ".misty/shared/agent-config",
            ".ssh/bots/bot_1/job_1/repo",
        ] {
            assert!(closed(path), "{path}");
        }
    }

    #[test]
    fn a_command_starts_only_inside_the_folder_it_may_change() {
        let tmp = tempfile::tempdir().unwrap();
        let mut cfg = sample_config(tmp.path());
        std::fs::create_dir_all(cfg.project_copy_root.join("web")).unwrap();
        cfg.work_dir = Some(cfg.project_copy_root.join("web"));
        assert!(ValidatedCommandLock::from_config(&cfg).is_ok());
        cfg.work_dir = Some(tmp.path().to_path_buf());
        assert!(ValidatedCommandLock::from_config(&cfg).is_err());
    }
}
