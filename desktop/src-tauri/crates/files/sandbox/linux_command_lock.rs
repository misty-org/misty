//! Linux Landlock LSM + seccomp-BPF command-lock sandbox (Milestone 14).
//!
//! Enforces:
//! - Landlock LSM filesystem confinement: read-only system bins/libs/caches,
//!   read-write ONLY inside `project_copy_root`, `scratch_dir`, and a private
//!   per-run temp directory. All home secrets (`~/.ssh`, `~/.aws`, `~/.misty`,
//!   etc.), browser profiles, and other projects are inaccessible.
//! - Seccomp-BPF filter blocking dangerous syscalls (`ptrace`, `mount`, `bpf`,
//!   `keyctl`, `unshare`, `setns`, `io_uring_setup`, etc.) and blocking network
//!   sockets (`AF_INET`, `AF_INET6`, `AF_UNIX`, `AF_NETLINK`, `AF_PACKET`) when
//!   `allow_network == false` (and keeping `AF_UNIX`/`AF_NETLINK`/`AF_PACKET`
//!   blocked even when `allow_network == true` so Docker sockets stay closed).
//! - Fails closed cleanly on kernels lacking Landlock LSM — NEVER falls back
//!   to unsandboxed execution.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};

/// System paths granted read-only inside the Linux Landlock ruleset so dev
/// tools (compilers, interpreters, dynamic linker, TLS roots) execute cleanly.
pub const LINUX_READONLY_SYSTEM_PATHS: &[&str] = &[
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
    "/dev/zero",
    "/dev/urandom",
    "/dev/random",
];

/// Portable BPF instruction matching Linux `struct sock_filter`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BpfInstruction {
    pub code: u16,
    pub jt: u8,
    pub jf: u8,
    pub k: u32,
}

/// Complete Landlock + seccomp-BPF plan built from a validated command-lock config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinuxCommandLockPlan {
    pub readonly_paths: Vec<PathBuf>,
    pub readwrite_paths: Vec<PathBuf>,
    pub allow_network: bool,
    pub allowed_tcp_ports: Vec<u16>,
    pub seccomp_blocked_syscalls: Vec<&'static str>,
}

/// Returns `true` if `ip` is loopback, RFC1918 private, link-local / cloud metadata,
/// IPv6 ULA (`fc00::/7`), IPv6 link-local (`fe80::/10`), IPv4-mapped private IPv6,
/// or otherwise non-public.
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
        || (o[0] == 100 && (o[1] & 0b1100_0000) == 64) // 100.64.0.0/10 CGNAT
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0.0/24
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // 198.18.0.0/15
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
        || (seg0 & 0xfe00) == 0xfc00 // fc00::/7 ULA
        || (seg0 & 0xffc0) == 0xfe80 // fe80::/10 link-local
}

/// Validates resolved outbound endpoints for Linux network confinement and returns
/// the sorted, deduplicated set of approved TCP connect ports for Landlock V4.
pub fn validate_network_endpoints(endpoints: &[(IpAddr, u16)]) -> Result<Vec<u16>, String> {
    if endpoints.is_empty() {
        return Err(
            "allow_network is true, but resolved_network_endpoints is empty (failing closed)."
                .to_owned(),
        );
    }
    let mut ports = BTreeSet::new();
    for &(ip, port) in endpoints {
        if is_forbidden_network_ip(ip) {
            return Err(format!(
                "Private, loopback, link-local, or metadata IP `{ip}` is forbidden inside the Linux command lock."
            ));
        }
        if port == 0 {
            return Err("Allowed TCP port cannot be 0.".to_owned());
        }
        ports.insert(port);
    }
    Ok(ports.into_iter().collect())
}

/// Constructs the deterministic Linux confinement plan (testable on all OSes).
pub fn build_linux_lock_plan(
    project_copy_root: &Path,
    scratch_dir: &Path,
    private_tmp: &Path,
    readonly_caches: &[PathBuf],
    allow_network: bool,
    resolved_network_endpoints: &[(IpAddr, u16)],
) -> Result<LinuxCommandLockPlan, String> {
    let allowed_tcp_ports = if allow_network {
        validate_network_endpoints(resolved_network_endpoints)?
    } else {
        Vec::new()
    };

    let mut readonly_paths: Vec<PathBuf> = LINUX_READONLY_SYSTEM_PATHS
        .iter()
        .map(PathBuf::from)
        .collect();
    for cache in readonly_caches {
        if !readonly_paths.contains(cache) {
            readonly_paths.push(cache.clone());
        }
    }

    let readwrite_paths = vec![
        project_copy_root.to_path_buf(),
        scratch_dir.to_path_buf(),
        private_tmp.to_path_buf(),
        // Scripts throw output away there, and nothing written to it can be read again.
        PathBuf::from("/dev/null"),
    ];

    let mut blocked = vec![
        "ptrace",
        "mount",
        "umount2",
        "pivot_root",
        "chroot",
        "kexec_load",
        "init_module",
        "finit_module",
        "delete_module",
        "bpf",
        "userfaultfd",
        "perf_event_open",
        "keyctl",
        "add_key",
        "request_key",
        "process_vm_readv",
        "process_vm_writev",
        "setns",
        "unshare",
        "io_uring_setup",
        "reboot",
        "swapon",
        "swapoff",
    ];
    if !allow_network {
        blocked.extend(["socket", "connect", "bind", "listen", "accept", "accept4"]);
    }

    Ok(LinuxCommandLockPlan {
        readonly_paths,
        readwrite_paths,
        allow_network,
        allowed_tcp_ports,
        seccomp_blocked_syscalls: blocked,
    })
}

/// Landlock access-right bitmask calculation for ABI versions 1..=5.
pub fn landlock_handled_fs_access(abi_version: u32) -> u64 {
    // ABI v1 rights (bits 0..=12).
    const ABI_V1: u64 = (1 << 0)  // EXECUTE
        | (1 << 1)  // WRITE_FILE
        | (1 << 2)  // READ_FILE
        | (1 << 3)  // READ_DIR
        | (1 << 4)  // REMOVE_DIR
        | (1 << 5)  // REMOVE_FILE
        | (1 << 6)  // MAKE_CHAR
        | (1 << 7)  // MAKE_DIR
        | (1 << 8)  // MAKE_REG
        | (1 << 9)  // MAKE_SOCK
        | (1 << 10) // MAKE_FIFO
        | (1 << 11) // MAKE_BLOCK
        | (1 << 12); // MAKE_SYM
    const REFER: u64 = 1 << 13; // ABI v2
    const TRUNCATE: u64 = 1 << 14; // ABI v3
    const IOCTL_DEV: u64 = 1 << 15; // ABI v5

    let mut rights = ABI_V1;
    if abi_version >= 2 {
        rights |= REFER;
    }
    if abi_version >= 3 {
        rights |= TRUNCATE;
    }
    if abi_version >= 5 {
        rights |= IOCTL_DEV;
    }
    rights
}

/// Landlock directory-only filesystem access bits (`READ_DIR`, `REMOVE_DIR`, `REMOVE_FILE`,
/// `MAKE_*`, `REFER`). Passing any of these bits on a non-directory path causes `EINVAL`.
pub const LANDLOCK_ACCESS_FS_DIR_ONLY_MASK: u64 = (1 << 3)  // READ_DIR
    | (1 << 4)  // REMOVE_DIR
    | (1 << 5)  // REMOVE_FILE
    | (1 << 6)  // MAKE_CHAR
    | (1 << 7)  // MAKE_DIR
    | (1 << 8)  // MAKE_REG
    | (1 << 9)  // MAKE_SOCK
    | (1 << 10) // MAKE_FIFO
    | (1 << 11) // MAKE_BLOCK
    | (1 << 12) // MAKE_SYM
    | (1 << 13); // REFER

/// Read-only Landlock filesystem rights valid on regular files/devices (execute + read file).
pub const LANDLOCK_ACCESS_FS_FILE_READ_ONLY: u64 = (1 << 0) | (1 << 2);

/// Read-only Landlock filesystem rights for directories (execute + read file + read dir).
pub const LANDLOCK_ACCESS_FS_READ_ONLY: u64 = LANDLOCK_ACCESS_FS_FILE_READ_ONLY | (1 << 3);

/// Read-write Landlock filesystem rights within an allowed directory subtree.
pub fn landlock_readwrite_access(abi_version: u32) -> u64 {
    // Omit MAKE_CHAR, MAKE_BLOCK, MAKE_SOCK so dev tools cannot create devices or sockets.
    let disallowed_dev_nodes: u64 = (1 << 6) | (1 << 9) | (1 << 11);
    landlock_handled_fs_access(abi_version) & !disallowed_dev_nodes
}

/// Read-write Landlock filesystem rights valid on regular files/devices (strictly excludes
/// all directory-only bits so `landlock_add_rule` never returns `EINVAL`).
pub fn landlock_file_readwrite_access(abi_version: u32) -> u64 {
    landlock_readwrite_access(abi_version) & !LANDLOCK_ACCESS_FS_DIR_ONLY_MASK
}

/// Selects directory vs file-compatible Landlock access rights based on `meta.is_dir()`.
pub fn landlock_rights_for_path(abi_version: u32, is_dir: bool, writable: bool) -> u64 {
    match (is_dir, writable) {
        (true, false) => LANDLOCK_ACCESS_FS_READ_ONLY,
        (false, false) => LANDLOCK_ACCESS_FS_FILE_READ_ONLY,
        (true, true) => landlock_readwrite_access(abi_version),
        (false, true) => landlock_file_readwrite_access(abi_version),
    }
}

/// Landlock ABI v4+ TCP network access rights (`BIND_TCP | CONNECT_TCP`).
pub const LANDLOCK_ACCESS_NET_BIND_TCP: u64 = 1 << 0;
pub const LANDLOCK_ACCESS_NET_CONNECT_TCP: u64 = 1 << 1;

/// Returns handled Landlock network access rights for `abi_version` (V4+ handles TCP bind/connect).
pub fn landlock_handled_net_access(abi_version: u32) -> u64 {
    if abi_version >= 4 {
        LANDLOCK_ACCESS_NET_BIND_TCP | LANDLOCK_ACCESS_NET_CONNECT_TCP
    } else {
        0
    }
}

/// Builds a seccomp-BPF denylist program for x86_64 or aarch64 Linux kernels.
/// Verifies syscall architecture first, denies dangerous syscalls with `EPERM`,
/// and denies network sockets when `allow_network == false` (or Unix/Netlink/Packet
/// sockets even when `allow_network == true`).
pub fn build_command_lock_seccomp_bpf(
    audit_arch: u32,
    blocked_syscall_numbers: &[u32],
    socket_syscall_nr: u32,
    allow_network: bool,
) -> Vec<BpfInstruction> {
    const BPF_LD_W_ABS: u16 = 0x20;
    const BPF_JMP_JEQ_K: u16 = 0x15;
    const BPF_RET_K: u16 = 0x06;
    const SECCOMP_RET_KILL_PROCESS: u32 = 0x8000_0000;
    const SECCOMP_RET_ERRNO_EPERM: u32 = 0x0005_0000 | 1; // EPERM = 1
    const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
    const OFFSET_NR: u32 = 0;
    const OFFSET_ARCH: u32 = 4;
    const OFFSET_ARG0_LOW: u32 = 16;

    // Socket address families blocked even when allow_network == true (no Docker Unix/Netlink/Packet).
    const AF_UNIX: u32 = 1;
    const AF_NETLINK: u32 = 16;
    const AF_PACKET: u32 = 17;
    const AF_VSOCK: u32 = 40;

    let insn = |code, k, jt, jf| BpfInstruction { code, jt, jf, k };
    let mut prog = vec![
        // 1. Validate architecture.
        insn(BPF_LD_W_ABS, OFFSET_ARCH, 0, 0),
        insn(BPF_JMP_JEQ_K, audit_arch, 1, 0),
        insn(BPF_RET_K, SECCOMP_RET_KILL_PROCESS, 0, 0),
        // 2. Load syscall number.
        insn(BPF_LD_W_ABS, OFFSET_NR, 0, 0),
    ];

    // 3. Deny each blocked syscall number with EPERM.
    for &nr in blocked_syscall_numbers {
        prog.push(insn(BPF_JMP_JEQ_K, nr, 0, 1));
        prog.push(insn(BPF_RET_K, SECCOMP_RET_ERRNO_EPERM, 0, 0));
    }

    // 4. Filter `socket(domain, ...)` when allow_network is true so Unix/Netlink/Packet stay closed.
    if allow_network {
        // If nr != socket_syscall_nr, skip the domain checks (1 load + 4 * 2 instructions = 9).
        prog.push(insn(BPF_JMP_JEQ_K, socket_syscall_nr, 0, 9));
        prog.push(insn(BPF_LD_W_ABS, OFFSET_ARG0_LOW, 0, 0));
        for family in [AF_UNIX, AF_NETLINK, AF_PACKET, AF_VSOCK] {
            prog.push(insn(BPF_JMP_JEQ_K, family, 0, 1));
            prog.push(insn(BPF_RET_K, SECCOMP_RET_ERRNO_EPERM, 0, 0));
        }
    }

    prog.push(insn(BPF_RET_K, SECCOMP_RET_ALLOW, 0, 0));
    prog
}

/// Probes the running Linux kernel's Landlock LSM ABI version.
#[cfg(target_os = "linux")]
pub fn landlock_abi_version() -> Option<u32> {
    const SYS_LANDLOCK_CREATE_RULESET: libc::c_long = 444;
    const LANDLOCK_CREATE_RULESET_VERSION: u32 = 1 << 0;
    // SAFETY: probing the Landlock ABI version passes null/0 and reads no memory.
    let version = unsafe {
        libc::syscall(
            SYS_LANDLOCK_CREATE_RULESET,
            std::ptr::null::<libc::c_void>(),
            0usize,
            LANDLOCK_CREATE_RULESET_VERSION,
        )
    };
    (version >= 1).then_some(version as u32)
}

#[cfg(not(target_os = "linux"))]
pub fn landlock_abi_version() -> Option<u32> {
    None
}

#[cfg(target_os = "linux")]
pub(crate) fn run_linux_locked(
    program: &str,
    args: &[String],
    config: &crate::sandbox::command_lock::ValidatedCommandLock,
) -> Result<crate::sandbox::command_lock::CommandLockResult, String> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use crate::sandbox::command_lock::{
        detect_runtime_cannot_run_here, CommandLockResult, MAX_CAPTURE_BYTES,
    };

    let Some(abi_version) = landlock_abi_version() else {
        return Ok(CommandLockResult::cannot_run_here(
            "can't run here: Linux kernel does not support Landlock LSM (requires Linux 5.13+)",
        ));
    };

    let private_tmp_guard = tempfile::Builder::new()
        .prefix(".misty-cmd-tmp-")
        .tempdir_in(&config.scratch_dir)
        .map_err(|e| format!("Could not create private temp directory: {e}"))?;
    let private_tmp = private_tmp_guard
        .path()
        .canonicalize()
        .map_err(|e| format!("Could not canonicalize private temp directory: {e}"))?;

    let plan = build_linux_lock_plan(
        &config.project_copy_root,
        &config.scratch_dir,
        &private_tmp,
        &config.readonly_caches,
        config.allow_network,
        &config.resolved_network_endpoints,
    )?;

    let collect_entries = |paths: &[PathBuf]| -> Vec<(CString, bool)> {
        paths
            .iter()
            .filter_map(|p| {
                let meta = std::fs::metadata(p).ok()?;
                let cstr = CString::new(p.as_os_str().as_bytes()).ok()?;
                Some((cstr, meta.is_dir()))
            })
            .collect()
    };
    let ro_entries = collect_entries(&plan.readonly_paths);
    let rw_entries = collect_entries(&plan.readwrite_paths);
    let allowed_tcp_ports = plan.allowed_tcp_ports.clone();

    let seccomp_filter = build_native_linux_seccomp(config.allow_network);
    let env_path = std::env::var("PATH")
        .unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin".to_owned());

    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(&config.project_copy_root)
        .env_clear()
        .env("PATH", env_path)
        .env("HOME", &config.scratch_dir)
        .env("TMPDIR", &private_tmp)
        .env("TEMP", &private_tmp)
        .env("TMP", &private_tmp)
        .env("LANG", "C.UTF-8")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    // SAFETY: `pre_exec` installs Landlock LSM ruleset + seccomp-BPF filter before `exec`.
    // Fails closed if any confinement syscall returns an error.
    unsafe {
        command.pre_exec(move || {
            let _ = libc::setpgid(0, 0);
            let core_limit = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            let _ = libc::setrlimit(libc::RLIMIT_CORE, &core_limit);
            apply_landlock_ruleset(abi_version, &ro_entries, &rw_entries, &allowed_tcp_ports)?;
            install_seccomp_filter(&seccomp_filter)?;
            Ok(())
        });
    }

    let mut child = command
        .spawn()
        .map_err(|e| format!("Failed to start Linux locked command `{program}`: {e}"))?;
    let child_pid = child.id() as libc::pid_t;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_reader =
        std::thread::spawn(move || read_capped_linux(stdout_pipe, MAX_CAPTURE_BYTES));
    let stderr_reader =
        std::thread::spawn(move || read_capped_linux(stderr_pipe, MAX_CAPTURE_BYTES));

    let deadline = Instant::now() + Duration::from_secs(config.timeout_secs);
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    // SAFETY: kills the child process group created in `pre_exec`.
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
                return Err(format!(
                    "Failed while waiting for Linux locked command: {e}"
                ));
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

#[cfg(target_os = "linux")]
fn read_capped_linux(pipe: Option<impl std::io::Read>, limit: usize) -> String {
    use std::io::Read as _;
    let Some(mut pipe) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let _ = pipe.by_ref().take(limit as u64).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

#[cfg(target_os = "linux")]
fn build_native_linux_seccomp(allow_network: bool) -> Vec<BpfInstruction> {
    #[cfg(target_arch = "x86_64")]
    const AUDIT_ARCH: u32 = 0xC000_003E;
    #[cfg(target_arch = "aarch64")]
    const AUDIT_ARCH: u32 = 0xC000_00B7;

    let mut blocked = vec![
        libc::SYS_ptrace as u32,
        libc::SYS_mount as u32,
        libc::SYS_umount2 as u32,
        libc::SYS_pivot_root as u32,
        libc::SYS_chroot as u32,
        libc::SYS_kexec_load as u32,
        libc::SYS_init_module as u32,
        libc::SYS_finit_module as u32,
        libc::SYS_delete_module as u32,
        libc::SYS_bpf as u32,
        libc::SYS_userfaultfd as u32,
        libc::SYS_perf_event_open as u32,
        libc::SYS_keyctl as u32,
        libc::SYS_add_key as u32,
        libc::SYS_request_key as u32,
        libc::SYS_process_vm_readv as u32,
        libc::SYS_process_vm_writev as u32,
        libc::SYS_setns as u32,
        libc::SYS_unshare as u32,
        libc::SYS_reboot as u32,
        libc::SYS_swapon as u32,
        libc::SYS_swapoff as u32,
    ];
    if !allow_network {
        blocked.extend([
            libc::SYS_socket as u32,
            libc::SYS_connect as u32,
            libc::SYS_bind as u32,
            libc::SYS_listen as u32,
            libc::SYS_accept as u32,
            libc::SYS_accept4 as u32,
            libc::SYS_sendto as u32,
            libc::SYS_sendmsg as u32,
        ]);
    }
    build_command_lock_seccomp_bpf(AUDIT_ARCH, &blocked, libc::SYS_socket as u32, allow_network)
}

#[cfg(target_os = "linux")]
unsafe fn apply_landlock_ruleset(
    abi_version: u32,
    readonly_paths: &[(std::ffi::CString, bool)],
    readwrite_paths: &[(std::ffi::CString, bool)],
    allowed_tcp_ports: &[u16],
) -> std::io::Result<()> {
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

    let handled_fs = landlock_handled_fs_access(abi_version);
    let handled_net = landlock_handled_net_access(abi_version);
    let ruleset_fd = if handled_net != 0 {
        let attr = RulesetAttrV4 {
            handled_access_fs: handled_fs,
            handled_access_net: handled_net,
        };
        libc::syscall(
            SYS_LANDLOCK_CREATE_RULESET,
            &attr as *const RulesetAttrV4,
            std::mem::size_of::<RulesetAttrV4>(),
            0u32,
        ) as libc::c_int
    } else {
        let attr = RulesetAttrV1 {
            handled_access_fs: handled_fs,
        };
        libc::syscall(
            SYS_LANDLOCK_CREATE_RULESET,
            &attr as *const RulesetAttrV1,
            std::mem::size_of::<RulesetAttrV1>(),
            0u32,
        ) as libc::c_int
    };
    if ruleset_fd < 0 {
        return Err(std::io::Error::last_os_error());
    }

    let add_paths = |paths: &[(std::ffi::CString, bool)], writable: bool| -> std::io::Result<()> {
        for (path, is_dir) in paths {
            let fd = libc::open(path.as_ptr(), libc::O_PATH | libc::O_CLOEXEC);
            if fd < 0 {
                continue;
            }
            let access = landlock_rights_for_path(abi_version, *is_dir, writable);
            let rule = PathBeneathAttr {
                allowed_access: access,
                parent_fd: fd,
            };
            let rc = libc::syscall(
                SYS_LANDLOCK_ADD_RULE,
                ruleset_fd,
                LANDLOCK_RULE_PATH_BENEATH,
                &rule as *const PathBeneathAttr,
                0u32,
            );
            libc::close(fd);
            if rc != 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(())
    };

    let fs_res = add_paths(readonly_paths, false).and_then(|()| add_paths(readwrite_paths, true));
    if let Err(err) = fs_res {
        libc::close(ruleset_fd);
        return Err(err);
    }

    if handled_net != 0 {
        for &port in allowed_tcp_ports {
            let rule = NetPortAttr {
                allowed_access: LANDLOCK_ACCESS_NET_CONNECT_TCP,
                port: u64::from(port),
            };
            let rc = libc::syscall(
                SYS_LANDLOCK_ADD_RULE,
                ruleset_fd,
                LANDLOCK_RULE_NET_PORT,
                &rule as *const NetPortAttr,
                0u32,
            );
            if rc != 0 {
                let err = std::io::Error::last_os_error();
                libc::close(ruleset_fd);
                return Err(err);
            }
        }
    }

    if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
        let err = std::io::Error::last_os_error();
        libc::close(ruleset_fd);
        return Err(err);
    }
    if libc::syscall(SYS_LANDLOCK_RESTRICT_SELF, ruleset_fd, 0u32) != 0 {
        let err = std::io::Error::last_os_error();
        libc::close(ruleset_fd);
        return Err(err);
    }
    libc::close(ruleset_fd);
    Ok(())
}

#[cfg(target_os = "linux")]
unsafe fn install_seccomp_filter(instructions: &[BpfInstruction]) -> std::io::Result<()> {
    let program = libc::sock_fprog {
        len: instructions.len() as u16,
        filter: instructions.as_ptr() as *mut libc::sock_filter,
    };
    if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
        return Err(std::io::Error::last_os_error());
    }
    if libc::prctl(
        libc::PR_SET_SECCOMP,
        libc::SECCOMP_MODE_FILTER,
        &program as *const libc::sock_fprog,
    ) != 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_lock_plan_scopes_writes_and_blocks_network_by_default() {
        let plan = build_linux_lock_plan(
            Path::new("/tmp/project"),
            Path::new("/tmp/scratch"),
            Path::new("/tmp/scratch/.tmp"),
            &[PathBuf::from("/var/cache/cargo")],
            false,
            &[],
        )
        .unwrap();
        assert_eq!(
            plan.readwrite_paths,
            [
                "/tmp/project",
                "/tmp/scratch",
                "/tmp/scratch/.tmp",
                "/dev/null"
            ]
            .map(PathBuf::from)
        );
        assert!(plan
            .readonly_paths
            .contains(&PathBuf::from("/var/cache/cargo")));
        assert!(!plan
            .readonly_paths
            .iter()
            .any(|p| p.to_string_lossy().contains(".ssh")));
        assert!(plan.allowed_tcp_ports.is_empty());
        assert!(plan.seccomp_blocked_syscalls.contains(&"socket"));
        assert!(plan.seccomp_blocked_syscalls.contains(&"ptrace"));
        assert!(plan.seccomp_blocked_syscalls.contains(&"keyctl"));
    }

    #[test]
    fn seccomp_bpf_builder_emits_arch_check_and_socket_filters() {
        let blocked = [101u32, 41u32, 42u32]; // ptrace, socket, connect
        let no_net = build_command_lock_seccomp_bpf(0xC000_003E, &blocked, 41, false);
        assert_eq!(no_net[1].k, 0xC000_003E);
        assert_eq!(no_net.last().unwrap().k, 0x7fff_0000);

        let with_net = build_command_lock_seccomp_bpf(0xC000_003E, &[101], 41, true);
        // Must include AF_UNIX (1) and AF_NETLINK (16) domain checks when network is enabled.
        assert!(with_net.iter().any(|ins| ins.k == 1 && ins.code == 0x15));
        assert!(with_net.iter().any(|ins| ins.k == 16 && ins.code == 0x15));
    }

    #[test]
    fn landlock_rights_separate_file_and_dir_bitmasks_across_abis() {
        let v1 = landlock_handled_fs_access(1);
        let v3 = landlock_handled_fs_access(3);
        assert!(v3 > v1);
        let dir_rw = landlock_readwrite_access(3);
        assert_eq!(dir_rw & (1 << 6), 0, "MAKE_CHAR must stay denied");
        assert_eq!(dir_rw & (1 << 9), 0, "MAKE_SOCK must stay denied");
        assert_eq!(dir_rw & (1 << 11), 0, "MAKE_BLOCK must stay denied");

        // Regular files must strictly exclude all directory-only bits (READ_DIR, REMOVE_*, MAKE_*, REFER).
        for abi in 1..=5 {
            let file_ro = landlock_rights_for_path(abi, false, false);
            let file_rw = landlock_rights_for_path(abi, false, true);
            let dir_ro = landlock_rights_for_path(abi, true, false);
            let dir_rw = landlock_rights_for_path(abi, true, true);
            let handled = landlock_handled_fs_access(abi);

            assert_eq!(file_ro & LANDLOCK_ACCESS_FS_DIR_ONLY_MASK, 0);
            assert_eq!(file_rw & LANDLOCK_ACCESS_FS_DIR_ONLY_MASK, 0);
            assert_ne!(dir_ro & (1 << 3), 0, "dir RO must include READ_DIR");
            assert_ne!(dir_rw & (1 << 3), 0, "dir RW must include READ_DIR");
            assert_eq!(file_ro & !handled, 0);
            assert_eq!(file_rw & !handled, 0);
            assert_eq!(dir_ro & !handled, 0);
            assert_eq!(dir_rw & !handled, 0);
        }

        // Landlock V4 enables TCP bind/connect filtering; older ABIs stay 0.
        assert_eq!(landlock_handled_net_access(3), 0);
        assert_eq!(
            landlock_handled_net_access(4),
            LANDLOCK_ACCESS_NET_BIND_TCP | LANDLOCK_ACCESS_NET_CONNECT_TCP
        );
    }

    #[test]
    fn network_endpoint_filter_rejects_loopback_private_link_local_and_metadata_ips() {
        for forbidden in [
            "127.0.0.1",
            "127.255.255.1",
            "10.0.0.1",
            "172.16.0.5",
            "172.31.255.254",
            "192.168.1.10",
            "169.254.169.254",
            "::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
        ] {
            let ip: IpAddr = forbidden.parse().unwrap();
            assert!(
                is_forbidden_network_ip(ip),
                "expected {forbidden} to be rejected"
            );
            assert!(validate_network_endpoints(&[(ip, 443)]).is_err());
        }

        // Empty endpoint list when allow_network == true fails closed.
        assert!(build_linux_lock_plan(
            Path::new("/tmp/project"),
            Path::new("/tmp/scratch"),
            Path::new("/tmp/scratch/.tmp"),
            &[],
            true,
            &[],
        )
        .is_err());

        // Public endpoints succeed and extract sorted unique TCP ports for Landlock V4.
        let plan = build_linux_lock_plan(
            Path::new("/tmp/project"),
            Path::new("/tmp/scratch"),
            Path::new("/tmp/scratch/.tmp"),
            &[],
            true,
            &[
                ("1.1.1.1".parse().unwrap(), 443),
                ("93.184.216.34".parse().unwrap(), 80),
                ("93.184.216.34".parse().unwrap(), 443),
            ],
        )
        .unwrap();
        assert_eq!(plan.allowed_tcp_ports, vec![80, 443]);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod runs {
    use super::*;
    use crate::sandbox::command_lock::{run_locked_command, CommandLockConfig, CommandLockResult};

    /// Runs a script the way a Bot's command runs, in a project of its own.
    fn run(root: &Path, script: &str) -> CommandLockResult {
        let (project, scratch) = (root.join("project"), root.join("scratch"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&scratch).unwrap();
        let config = CommandLockConfig {
            project_copy_root: project,
            scratch_dir: scratch,
            readonly_caches: Vec::new(),
            allowed_network_hosts: Vec::new(),
            allow_network: false,
            timeout_secs: 20,
            trial_enabled: false,
        };
        run_locked_command("sh", &["-c".to_owned(), script.to_owned()], &config).unwrap()
    }

    #[test]
    fn a_command_works_in_its_project_and_reaches_nothing_else() {
        if landlock_abi_version().is_none() {
            let root = tempfile::tempdir().unwrap();
            let ran = run(root.path(), "echo ran > out");
            assert!(ran.cannot_run_here_reason.is_some());
            assert!(!root.path().join("project/out").exists());
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let secret = root.path().join("secret");
        std::fs::write(&secret, "do not read").unwrap();

        let ran = run(
            root.path(),
            "echo made > out && cat out && echo quiet > /dev/null && mkdir -p a/b && mv out a/b/out && ls a/b",
        );
        assert_eq!(
            (ran.exit_code, ran.stdout.as_str()),
            (0, "made\nout\n"),
            "{}",
            ran.stderr
        );

        for script in [
            format!("cat {}", secret.display()),
            format!("echo changed > {}", secret.display()),
            format!("ls {}", root.path().display()),
            "cat /etc/passwd".to_owned(),
            "python3 -c 'import socket; socket.socket()'".to_owned(),
        ] {
            let ran = run(root.path(), &script);
            assert_ne!(ran.exit_code, 0, "{script}: {}", ran.stdout);
            assert_eq!(ran.stdout, "", "{script}");
        }
        assert_eq!(std::fs::read_to_string(&secret).unwrap(), "do not read");
    }
}
