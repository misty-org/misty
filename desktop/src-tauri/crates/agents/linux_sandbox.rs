#![cfg_attr(not(target_os = "linux"), allow(dead_code))]
//! Linux Landlock LSM + seccomp-BPF command-lock runner for `misty-agents`.
//!
//! Combines Landlock filesystem rules (read-only system/toolchain/cache roots,
//! read-write ONLY inside `project_copy_root`, `scratch_dir`, and per-run
//! private temp) with `crate::confine::confine_command_lock` seccomp-BPF
//! filtering. Fails closed on kernels without Landlock LSM support.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::path::{Component, Path, PathBuf};

/// System paths mounted read-only under Landlock so dev tools can execute.
pub const READONLY_SYSTEM_PATHS: &[&str] = &[
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/lib64",
    "/etc/alternatives",
    "/etc/ld.so.cache",
    "/etc/ld.so.conf",
    "/etc/ld.so.conf.d",
    "/etc/localtime",
    "/etc/nsswitch.conf",
    "/etc/resolv.conf",
    "/etc/hosts",
    "/etc/ssl",
    "/etc/ca-certificates",
    "/proc/self",
    "/dev/null",
    "/dev/zero",
    "/dev/urandom",
    "/dev/random",
];

/// Home-relative directories that must never overlap any allowed path.
const DENIED_SECRET_SUBPATHS: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".kube",
    ".netrc",
    ".claude",
    ".codex",
    ".misty",
    ".docker",
    ".config/google-chrome",
    ".config/chromium",
    ".mozilla",
];

/// Parsed `misty-agents command-lock` invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinuxSandboxRequest {
    pub project_copy_root: PathBuf,
    pub scratch_dir: PathBuf,
    pub readonly_caches: Vec<PathBuf>,
    pub allow_network: bool,
    pub allowed_network_hosts: Vec<String>,
    pub program: OsString,
    pub args: Vec<OsString>,
}

/// Parses `misty-agents command-lock --project <dir> --scratch <dir> [--cache <dir>]... [--allow-network] [--allow-host <host[:port]>]... -- <program> [args...]`.
pub fn parse_cli_args(raw: &[OsString]) -> Result<LinuxSandboxRequest, String> {
    let mut project_copy_root: Option<PathBuf> = None;
    let mut scratch_dir: Option<PathBuf> = None;
    let mut readonly_caches: Vec<PathBuf> = Vec::new();
    let mut allow_network = false;
    let mut allowed_network_hosts: Vec<String> = Vec::new();

    let mut idx = 0;
    while idx < raw.len() {
        let Some(flag) = raw[idx].to_str() else {
            return Err("Invalid UTF-8 flag for command-lock.".to_owned());
        };
        match flag {
            "--project" => {
                idx += 1;
                let value = raw
                    .get(idx)
                    .ok_or_else(|| "Missing path after `--project`.".to_owned())?;
                project_copy_root = Some(PathBuf::from(value));
            }
            "--scratch" => {
                idx += 1;
                let value = raw
                    .get(idx)
                    .ok_or_else(|| "Missing path after `--scratch`.".to_owned())?;
                scratch_dir = Some(PathBuf::from(value));
            }
            "--cache" => {
                idx += 1;
                let value = raw
                    .get(idx)
                    .ok_or_else(|| "Missing path after `--cache`.".to_owned())?;
                readonly_caches.push(PathBuf::from(value));
            }
            "--allow-network" => {
                allow_network = true;
            }
            "--allow-host" => {
                idx += 1;
                let value = raw
                    .get(idx)
                    .and_then(|v| v.to_str())
                    .ok_or_else(|| "Missing UTF-8 host after `--allow-host`.".to_owned())?;
                allowed_network_hosts.push(value.to_owned());
            }
            "--" => {
                idx += 1;
                break;
            }
            other => {
                return Err(format!("Unknown command-lock flag `{other}`."));
            }
        }
        idx += 1;
    }

    let program = raw
        .get(idx)
        .cloned()
        .ok_or_else(|| "Missing target program after `--`.".to_owned())?;
    if program.to_string_lossy().starts_with('-') {
        return Err("Target program cannot start with `-`.".to_owned());
    }
    let args = raw[idx + 1..].to_vec();

    let project_copy_root =
        project_copy_root.ok_or_else(|| "Missing required `--project <dir>`.".to_owned())?;
    let scratch_dir =
        scratch_dir.ok_or_else(|| "Missing required `--scratch <dir>`.".to_owned())?;

    validate_no_traversal(&project_copy_root, "project")?;
    validate_no_traversal(&scratch_dir, "scratch")?;
    for cache in &readonly_caches {
        validate_no_traversal(cache, "cache")?;
    }

    Ok(LinuxSandboxRequest {
        project_copy_root,
        scratch_dir,
        readonly_caches,
        allow_network,
        allowed_network_hosts,
        program,
        args,
    })
}

fn validate_no_traversal(path: &Path, label: &str) -> Result<(), String> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(format!("{label} path cannot contain `..` traversal."));
    }
    Ok(())
}

/// Checks whether `candidate` overlaps a protected home secret directory.
pub fn overlaps_secret_dir(candidate: &Path, home: &Path) -> bool {
    if candidate == home {
        return true;
    }
    for rel in DENIED_SECRET_SUBPATHS {
        let secret = home.join(rel);
        if candidate.starts_with(&secret) || secret.starts_with(candidate) {
            return true;
        }
    }
    false
}

/// Landlock access-right bitmask for ABI versions 1..=5.
pub fn handled_fs_rights(abi_version: u32) -> u64 {
    const ABI_V1: u64 = (1 << 0)
        | (1 << 1)
        | (1 << 2)
        | (1 << 3)
        | (1 << 4)
        | (1 << 5)
        | (1 << 6)
        | (1 << 7)
        | (1 << 8)
        | (1 << 9)
        | (1 << 10)
        | (1 << 11)
        | (1 << 12);
    let mut rights = ABI_V1;
    if abi_version >= 2 {
        rights |= 1 << 13; // REFER
    }
    if abi_version >= 3 {
        rights |= 1 << 14; // TRUNCATE
    }
    if abi_version >= 5 {
        rights |= 1 << 15; // IOCTL_DEV
    }
    rights
}

/// Landlock directory-only filesystem access bits (`READ_DIR`, `REMOVE_DIR`, `REMOVE_FILE`,
/// `MAKE_*`, `REFER`). Passing these bits on regular files or devices triggers `EINVAL`.
pub const DIR_ONLY_RIGHTS_MASK: u64 = (1 << 3)
    | (1 << 4)
    | (1 << 5)
    | (1 << 6)
    | (1 << 7)
    | (1 << 8)
    | (1 << 9)
    | (1 << 10)
    | (1 << 11)
    | (1 << 12)
    | (1 << 13);

/// Read-only Landlock filesystem rights valid on regular files/devices (execute + read file).
pub const LANDLOCK_ACCESS_FS_FILE_READ_ONLY: u64 = (1 << 0) | (1 << 2);

/// Read-only Landlock filesystem rights for directories (execute + read file + read dir).
pub const READ_ONLY_RIGHTS: u64 = LANDLOCK_ACCESS_FS_FILE_READ_ONLY | (1 << 3);

pub fn read_write_rights(abi_version: u32) -> u64 {
    // Disallow device and unix-socket creation even inside writable directories.
    let device_or_sock = (1 << 6) | (1 << 9) | (1 << 11);
    handled_fs_rights(abi_version) & !device_or_sock
}

/// Read-write Landlock filesystem rights valid on regular files/devices (excludes dir-only bits).
pub fn file_read_write_rights(abi_version: u32) -> u64 {
    read_write_rights(abi_version) & !DIR_ONLY_RIGHTS_MASK
}

/// Selects directory vs file-compatible Landlock rights based on `meta.is_dir()`.
pub fn rights_for_path_kind(abi_version: u32, is_dir: bool, writable: bool) -> u64 {
    match (is_dir, writable) {
        (true, false) => READ_ONLY_RIGHTS,
        (false, false) => LANDLOCK_ACCESS_FS_FILE_READ_ONLY,
        (true, true) => read_write_rights(abi_version),
        (false, true) => file_read_write_rights(abi_version),
    }
}

pub const LANDLOCK_ACCESS_NET_BIND_TCP: u64 = 1 << 0;
pub const LANDLOCK_ACCESS_NET_CONNECT_TCP: u64 = 1 << 1;

pub fn handled_net_rights(abi_version: u32) -> u64 {
    if abi_version >= 4 {
        LANDLOCK_ACCESS_NET_BIND_TCP | LANDLOCK_ACCESS_NET_CONNECT_TCP
    } else {
        0
    }
}

/// Returns `true` for loopback, RFC1918 private, link-local / cloud metadata,
/// IPv6 ULA (`fc00::/7`), IPv6 link-local (`fe80::/10`), and IPv4-mapped private IPs.
pub fn is_forbidden_network_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_forbidden_v4(v4),
        IpAddr::V6(v6) => is_forbidden_v6(v6),
    }
}

fn is_forbidden_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0b1100_0000) == 64)
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
        || o[0] >= 240
}

fn is_forbidden_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_forbidden_v4(v4);
    }
    let seg0 = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg0 & 0xfe00) == 0xfc00
        || (seg0 & 0xffc0) == 0xfe80
}

fn is_forbidden_hostname(host_lower: &str) -> bool {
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

fn split_host_port(input: &str) -> Result<(&str, Option<u16>), String> {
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

/// Resolves and validates explicitly allowed outbound network hosts (`host` or `host:port`),
/// rejecting loopback/private/link-local/metadata IPs and returning approved `(IpAddr, port)` pairs.
pub fn resolve_network_endpoints(hosts: &[String]) -> Result<Vec<(IpAddr, u16)>, String> {
    if hosts.is_empty() {
        return Err(
            "allow_network is true, but no `--allow-host` endpoints were provided (failing closed)."
                .to_owned(),
        );
    }
    let mut resolved = Vec::new();
    for raw in hosts {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        if trimmed.is_empty()
            || lower.starts_with("unix:")
            || lower.contains("docker.sock")
            || lower.contains("podman.sock")
            || lower.contains('/')
        {
            return Err(format!("`{trimmed}` is not an allowed public TCP host."));
        }
        let (host, explicit_port) = split_host_port(trimmed)?;
        let host_lower = host.trim_end_matches('.').to_ascii_lowercase();
        if is_forbidden_hostname(&host_lower) {
            return Err(format!(
                "Private, loopback, or metadata host `{host}` is forbidden."
            ));
        }
        let ports: Vec<u16> = match explicit_port {
            Some(port) => vec![port],
            None => vec![443, 80],
        };
        if let Ok(ip) = host_lower.parse::<IpAddr>() {
            if is_forbidden_network_ip(ip) {
                return Err(format!(
                    "Private, loopback, link-local, or metadata IP `{ip}` is forbidden."
                ));
            }
            for &port in &ports {
                if !resolved.contains(&(ip, port)) {
                    resolved.push((ip, port));
                }
            }
            continue;
        }
        let addrs: Vec<IpAddr> = (host_lower.as_str(), ports[0])
            .to_socket_addrs()
            .map_err(|e| format!("Could not resolve allowed host `{host}`: {e}"))?
            .map(|sa| sa.ip())
            .collect();
        if addrs.is_empty() {
            return Err(format!("Allowed host `{host}` resolved to no addresses."));
        }
        for ip in addrs {
            if is_forbidden_network_ip(ip) {
                return Err(format!(
                    "Allowed host `{host}` resolved to private/reserved IP `{ip}` (blocked)."
                ));
            }
            for &port in &ports {
                if !resolved.contains(&(ip, port)) {
                    resolved.push((ip, port));
                }
            }
        }
    }
    Ok(resolved)
}

/// Validates already-resolved `(IpAddr, u16)` endpoints and extracts sorted unique TCP ports
/// for Landlock V4 `LANDLOCK_RULE_NET_PORT` rules.
pub fn validate_resolved_endpoints(endpoints: &[(IpAddr, u16)]) -> Result<Vec<u16>, String> {
    if endpoints.is_empty() {
        return Err("Allowed network endpoints cannot be empty.".to_owned());
    }
    let mut ports = BTreeSet::new();
    for &(ip, port) in endpoints {
        if is_forbidden_network_ip(ip) {
            return Err(format!(
                "Private, loopback, link-local, or metadata IP `{ip}` is forbidden."
            ));
        }
        if port == 0 {
            return Err("Allowed TCP port cannot be 0.".to_owned());
        }
        ports.insert(port);
    }
    Ok(ports.into_iter().collect())
}

/// Entrypoint for `misty-agents command-lock ...`.
pub fn run_cli(raw: &[OsString]) -> i32 {
    let request = match parse_cli_args(raw) {
        Ok(req) => req,
        Err(err) => {
            eprintln!("misty-agents command-lock: {err}");
            return 2;
        }
    };

    #[cfg(target_os = "linux")]
    {
        match exec_confined(&request) {
            Ok(()) => 0,
            Err(err) => {
                eprintln!("misty-agents command-lock: {err}");
                126
            }
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = request;
        eprintln!("can't run here: Linux Landlock command lock is only available on Linux");
        126
    }
}

#[cfg(target_os = "linux")]
pub fn probe_landlock_abi() -> Option<u32> {
    const SYS_LANDLOCK_CREATE_RULESET: libc::c_long = 444;
    const LANDLOCK_CREATE_RULESET_VERSION: u32 = 1 << 0;
    // SAFETY: version probe passes null pointer and size 0.
    let abi = unsafe {
        libc::syscall(
            SYS_LANDLOCK_CREATE_RULESET,
            std::ptr::null::<libc::c_void>(),
            0usize,
            LANDLOCK_CREATE_RULESET_VERSION,
        )
    };
    (abi >= 1).then_some(abi as u32)
}

#[cfg(target_os = "linux")]
fn exec_confined(req: &LinuxSandboxRequest) -> Result<(), String> {
    use std::os::unix::process::CommandExt;

    let Some(abi_version) = probe_landlock_abi() else {
        return Err(
            "can't run here: Linux kernel does not support Landlock LSM (failing closed)"
                .to_owned(),
        );
    };

    let project = req
        .project_copy_root
        .canonicalize()
        .map_err(|e| format!("Invalid project copy root: {e}"))?;
    let scratch = req
        .scratch_dir
        .canonicalize()
        .map_err(|e| format!("Invalid scratch dir: {e}"))?;

    if let Some(home) = std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|h| h.canonicalize().ok())
    {
        if overlaps_secret_dir(&project, &home) || overlaps_secret_dir(&scratch, &home) {
            return Err(
                "Refusing to grant Landlock write access to home or secret directories.".to_owned(),
            );
        }
        for cache in &req.readonly_caches {
            if let Ok(canon) = cache.canonicalize() {
                if overlaps_secret_dir(&canon, &home) {
                    return Err(format!(
                        "Refusing to mount secret directory `{}` as read-only cache.",
                        canon.display()
                    ));
                }
            }
        }
    }

    let allowed_tcp_ports = if req.allow_network {
        let resolved = resolve_network_endpoints(&req.allowed_network_hosts)?;
        validate_resolved_endpoints(&resolved)?
    } else {
        Vec::new()
    };

    let mut ro_paths: Vec<PathBuf> = READONLY_SYSTEM_PATHS
        .iter()
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect();
    for cache in &req.readonly_caches {
        if let Ok(canon) = cache.canonicalize() {
            ro_paths.push(canon);
        }
    }
    let rw_paths: Vec<PathBuf> = vec![project.clone(), scratch.clone()];

    apply_landlock(abi_version, &ro_paths, &rw_paths, &allowed_tcp_ports)
        .map_err(|e| format!("can't run here: Landlock setup failed (failing closed): {e}"))?;

    crate::confine::confine_command_lock(req.allow_network)
        .map_err(|e| format!("can't run here: seccomp-BPF setup failed (failing closed): {e}"))?;

    let env_path = std::env::var("PATH")
        .unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin".to_owned());
    let err = std::process::Command::new(&req.program)
        .args(&req.args)
        .current_dir(&project)
        .env_clear()
        .env("PATH", env_path)
        .env("HOME", &scratch)
        .env("TMPDIR", &scratch)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .exec();
    Err(format!(
        "Failed to exec `{}`: {err}",
        req.program.to_string_lossy()
    ))
}

#[cfg(target_os = "linux")]
fn apply_landlock(
    abi_version: u32,
    readonly: &[PathBuf],
    readwrite: &[PathBuf],
    allowed_tcp_ports: &[u16],
) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    const SYS_LANDLOCK_CREATE_RULESET: libc::c_long = 444;
    const SYS_LANDLOCK_ADD_RULE: libc::c_long = 445;
    const SYS_LANDLOCK_RESTRICT_SELF: libc::c_long = 446;
    const LANDLOCK_RULE_PATH_BENEATH: u32 = 1;
    const LANDLOCK_RULE_NET_PORT: u32 = 2;

    #[repr(C)]
    struct RulesetAttrV1 {
        handled_access_fs: u64,
    }
    #[repr(C)]
    struct RulesetAttrV4 {
        handled_access_fs: u64,
        handled_access_net: u64,
    }
    #[repr(C, packed)]
    struct PathBeneathAttr {
        allowed_access: u64,
        parent_fd: libc::c_int,
    }
    #[repr(C)]
    struct NetPortAttr {
        allowed_access: u64,
        port: u64,
    }

    let handled_fs = handled_fs_rights(abi_version);
    let handled_net = handled_net_rights(abi_version);
    // SAFETY: valid struct pointer and size for Landlock ruleset creation.
    let ruleset_fd = if handled_net != 0 {
        let attr = RulesetAttrV4 {
            handled_access_fs: handled_fs,
            handled_access_net: handled_net,
        };
        unsafe {
            libc::syscall(
                SYS_LANDLOCK_CREATE_RULESET,
                &attr as *const RulesetAttrV4,
                std::mem::size_of::<RulesetAttrV4>(),
                0u32,
            ) as libc::c_int
        }
    } else {
        let attr = RulesetAttrV1 {
            handled_access_fs: handled_fs,
        };
        unsafe {
            libc::syscall(
                SYS_LANDLOCK_CREATE_RULESET,
                &attr as *const RulesetAttrV1,
                std::mem::size_of::<RulesetAttrV1>(),
                0u32,
            ) as libc::c_int
        }
    };
    if ruleset_fd < 0 {
        return Err(std::io::Error::last_os_error());
    }

    let add = |paths: &[PathBuf], writable: bool| -> std::io::Result<()> {
        for path in paths {
            let Ok(meta) = std::fs::metadata(path) else {
                continue;
            };
            let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) else {
                continue;
            };
            // SAFETY: NUL-terminated path opened with O_PATH|O_CLOEXEC and closed below.
            let fd = unsafe { libc::open(cpath.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
            if fd < 0 {
                continue;
            }
            let rights = rights_for_path_kind(abi_version, meta.is_dir(), writable);
            let rule = PathBeneathAttr {
                allowed_access: rights,
                parent_fd: fd,
            };
            // SAFETY: valid ruleset_fd and PathBeneathAttr.
            let rc = unsafe {
                libc::syscall(
                    SYS_LANDLOCK_ADD_RULE,
                    ruleset_fd,
                    LANDLOCK_RULE_PATH_BENEATH,
                    &rule as *const PathBeneathAttr,
                    0u32,
                )
            };
            unsafe { libc::close(fd) };
            if rc != 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(())
    };

    if let Err(err) = add(readonly, false).and_then(|()| add(readwrite, true)) {
        unsafe { libc::close(ruleset_fd) };
        return Err(err);
    }

    if handled_net != 0 {
        for &port in allowed_tcp_ports {
            let rule = NetPortAttr {
                allowed_access: LANDLOCK_ACCESS_NET_CONNECT_TCP,
                port: u64::from(port),
            };
            // SAFETY: valid ruleset_fd and NetPortAttr.
            let rc = unsafe {
                libc::syscall(
                    SYS_LANDLOCK_ADD_RULE,
                    ruleset_fd,
                    LANDLOCK_RULE_NET_PORT,
                    &rule as *const NetPortAttr,
                    0u32,
                )
            };
            if rc != 0 {
                let err = std::io::Error::last_os_error();
                unsafe { libc::close(ruleset_fd) };
                return Err(err);
            }
        }
    }

    // SAFETY: enables PR_SET_NO_NEW_PRIVS then applies Landlock ruleset to self.
    let restricted = unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0
            && libc::syscall(SYS_LANDLOCK_RESTRICT_SELF, ruleset_fd, 0u32) == 0
    };
    let last_err = std::io::Error::last_os_error();
    unsafe { libc::close(ruleset_fd) };
    if restricted {
        Ok(())
    } else {
        Err(last_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_command_lock_cli_and_rejects_traversal_and_dash_programs() {
        let args: Vec<OsString> = vec![
            "--project".into(),
            "/tmp/project".into(),
            "--scratch".into(),
            "/tmp/scratch".into(),
            "--cache".into(),
            "/var/cache/cargo".into(),
            "--".into(),
            "cargo".into(),
            "test".into(),
        ];
        let parsed = parse_cli_args(&args).unwrap();
        assert_eq!(parsed.project_copy_root, PathBuf::from("/tmp/project"));
        assert_eq!(parsed.scratch_dir, PathBuf::from("/tmp/scratch"));
        assert_eq!(
            parsed.readonly_caches,
            vec![PathBuf::from("/var/cache/cargo")]
        );
        assert!(!parsed.allow_network);
        assert_eq!(parsed.program, OsString::from("cargo"));
        assert_eq!(parsed.args, vec![OsString::from("test")]);

        let bad_traversal: Vec<OsString> = vec![
            "--project".into(),
            "/tmp/../etc".into(),
            "--scratch".into(),
            "/tmp/scratch".into(),
            "--".into(),
            "ls".into(),
        ];
        assert!(parse_cli_args(&bad_traversal).is_err());

        let bad_prog: Vec<OsString> = vec![
            "--project".into(),
            "/tmp/p".into(),
            "--scratch".into(),
            "/tmp/s".into(),
            "--".into(),
            "-evil".into(),
        ];
        assert!(parse_cli_args(&bad_prog).is_err());
    }

    #[test]
    fn detects_overlapping_secret_directories() {
        let home = Path::new("/home/alice");
        assert!(overlaps_secret_dir(home, home));
        assert!(overlaps_secret_dir(&home.join(".ssh"), home));
        assert!(overlaps_secret_dir(&home.join(".misty/bots"), home));
        assert!(!overlaps_secret_dir(&home.join("work/project-copy"), home));
    }

    #[test]
    fn landlock_file_and_dir_bitmasks_exclude_dir_only_bits_on_files() {
        for abi in 1..=5 {
            let file_ro = rights_for_path_kind(abi, false, false);
            let file_rw = rights_for_path_kind(abi, false, true);
            let dir_ro = rights_for_path_kind(abi, true, false);
            let dir_rw = rights_for_path_kind(abi, true, true);
            let handled = handled_fs_rights(abi);

            assert_eq!(file_ro & DIR_ONLY_RIGHTS_MASK, 0);
            assert_eq!(file_rw & DIR_ONLY_RIGHTS_MASK, 0);
            assert_ne!(dir_ro & (1 << 3), 0);
            assert_ne!(dir_rw & (1 << 3), 0);
            assert_eq!(file_ro & !handled, 0);
            assert_eq!(file_rw & !handled, 0);
            assert_eq!(dir_ro & !handled, 0);
            assert_eq!(dir_rw & !handled, 0);
        }
        assert_eq!(handled_net_rights(3), 0);
        assert_eq!(
            handled_net_rights(4),
            LANDLOCK_ACCESS_NET_BIND_TCP | LANDLOCK_ACCESS_NET_CONNECT_TCP
        );
    }

    #[test]
    fn network_filter_rejects_loopback_private_link_local_and_metadata_endpoints() {
        for forbidden in [
            "127.0.0.1:443",
            "10.0.0.1:443",
            "172.16.0.1:443",
            "192.168.1.1:443",
            "169.254.169.254:80",
            "[::1]:443",
            "[fc00::1]:443",
            "[fe80::1]:443",
            "localhost:8080",
            "metadata.google.internal:80",
            "unix:///var/run/docker.sock",
        ] {
            assert!(
                resolve_network_endpoints(&[forbidden.to_owned()]).is_err(),
                "expected `{forbidden}` to be denied"
            );
        }

        let public = resolve_network_endpoints(&["1.1.1.1:443".to_owned()]).unwrap();
        assert_eq!(validate_resolved_endpoints(&public).unwrap(), vec![443]);
    }
}
