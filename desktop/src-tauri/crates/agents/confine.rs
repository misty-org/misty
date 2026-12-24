//! Keeps the worker away from the person's files, the network and other programs on Linux. macOS and Windows start
//! it inside a sandbox; here it gives those powers up itself, before it reads anything it was sent.

use std::io;

/// Passes when the call's argument at this position is exactly this value.
type Only = Option<(u32, u32)>;

#[cfg(target_arch = "x86_64")]
const ARCHITECTURE: u32 = 0xC000_003E;
#[cfg(target_arch = "aarch64")]
const ARCHITECTURE: u32 = 0xC000_00B7;

const PR_SET_VMA: u32 = 0x5356_4d41;

/// Memory, threads, time and descriptors that are already open. Everything else is refused, which leaves out opening
/// files, sockets, starting programs, signals to others and terminal control.
fn allowed() -> Vec<(libc::c_long, Only)> {
    let own = std::process::id();
    let mut calls: Vec<(libc::c_long, Only)> = [
        libc::SYS_read,
        libc::SYS_write,
        libc::SYS_readv,
        libc::SYS_writev,
        libc::SYS_close,
        libc::SYS_fstat,
        libc::SYS_lseek,
        libc::SYS_ppoll,
        libc::SYS_mmap,
        libc::SYS_mprotect,
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_madvise,
        libc::SYS_brk,
        libc::SYS_membarrier,
        libc::SYS_futex,
        libc::SYS_clone,
        libc::SYS_clone3,
        libc::SYS_set_robust_list,
        libc::SYS_set_tid_address,
        libc::SYS_rseq,
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        libc::SYS_sigaltstack,
        libc::SYS_restart_syscall,
        libc::SYS_sched_yield,
        libc::SYS_sched_getaffinity,
        libc::SYS_nanosleep,
        libc::SYS_clock_nanosleep,
        libc::SYS_clock_gettime,
        libc::SYS_clock_getres,
        libc::SYS_gettimeofday,
        libc::SYS_getrandom,
        libc::SYS_getpid,
        libc::SYS_gettid,
        libc::SYS_exit,
        libc::SYS_exit_group,
    ]
    .into_iter()
    .map(|call| (call, None))
    .collect();
    #[cfg(target_arch = "x86_64")]
    calls.push((libc::SYS_poll, None));
    calls.extend([
        (libc::SYS_tgkill, Some((0, own))),
        (libc::SYS_prlimit64, Some((0, 0))),
        (libc::SYS_setpriority, Some((1, 0))),
        (libc::SYS_prctl, Some((0, libc::PR_SET_NAME as u32))),
        (libc::SYS_prctl, Some((0, PR_SET_VMA))),
    ]);
    calls
}

fn filter() -> Vec<libc::sock_filter> {
    const LOAD: u16 = (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16;
    const SAME: u16 = (libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K) as u16;
    const ANSWER: u16 = (libc::BPF_RET | libc::BPF_K) as u16;
    const NUMBER: u32 = 0;
    const ARCH: u32 = 4;
    const ARGUMENTS: u32 = 16;
    let step = |code, k, jt, jf| libc::sock_filter { code, jt, jf, k };
    let mut program = vec![
        step(LOAD, ARCH, 0, 0),
        step(SAME, ARCHITECTURE, 1, 0),
        step(ANSWER, libc::SECCOMP_RET_KILL_PROCESS, 0, 0),
    ];
    for (call, only) in allowed() {
        program.push(step(LOAD, NUMBER, 0, 0));
        match only {
            None => program.push(step(SAME, call as u32, 0, 1)),
            Some((at, value)) => {
                // The filter sees each argument as two halves, the lower one first.
                let low = ARGUMENTS + 8 * at;
                program.extend([
                    step(SAME, call as u32, 0, 5),
                    step(LOAD, low, 0, 0),
                    step(SAME, value, 0, 3),
                    step(LOAD, low + 4, 0, 0),
                    step(SAME, 0, 0, 1),
                ]);
            }
        }
        program.push(step(ANSWER, libc::SECCOMP_RET_ALLOW, 0, 0));
    }
    program.push(step(
        ANSWER,
        libc::SECCOMP_RET_ERRNO | libc::EPERM as u32,
        0,
        0,
    ));
    program
}

/// Call while the process has one thread. Nothing it gives up comes back.
pub fn confine() -> io::Result<()> {
    let steps = filter();
    install_bpf_program(&steps)
}

/// Installs a compiled seccomp-BPF filter program after locking `PR_SET_NO_NEW_PRIVS`.
/// Shared by both the pure-data document worker (`confine`) and the Linux command-lock
/// sandbox (`linux_sandbox`).
pub(crate) fn install_bpf_program(steps: &[libc::sock_filter]) -> io::Result<()> {
    let mut owned = steps.to_vec();
    let program = libc::sock_fprog {
        len: owned.len() as u16,
        filter: owned.as_mut_ptr(),
    };
    // SAFETY: plain calls about this process; `program` and its steps live through the second one.
    let done = unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0
            && libc::prctl(
                libc::PR_SET_SECCOMP,
                libc::SECCOMP_MODE_FILTER,
                &program as *const libc::sock_fprog,
            ) == 0
    };
    if done {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Builds a seccomp-BPF filter for Linux dev-tool command locking:
/// - Kills the process on syscall architecture mismatch.
/// - Blocks dangerous kernel/debugging/keychain/namespace syscalls with `EPERM`.
/// - When `allow_network == false`, blocks socket creation and connections.
/// - When `allow_network == true`, still blocks `AF_UNIX`, `AF_NETLINK`, `AF_PACKET`,
///   and `AF_VSOCK` so Docker daemon sockets and netlink stay closed.
pub(crate) fn command_lock_filter(allow_network: bool) -> Vec<libc::sock_filter> {
    const LOAD: u16 = (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16;
    const SAME: u16 = (libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K) as u16;
    const ANSWER: u16 = (libc::BPF_RET | libc::BPF_K) as u16;
    const NUMBER: u32 = 0;
    const ARCH: u32 = 4;
    const ARG0: u32 = 16;

    let step = |code, k, jt, jf| libc::sock_filter { code, jt, jf, k };
    let mut blocked: Vec<libc::c_long> = vec![
        libc::SYS_ptrace,
        libc::SYS_mount,
        libc::SYS_umount2,
        libc::SYS_pivot_root,
        libc::SYS_chroot,
        libc::SYS_kexec_load,
        libc::SYS_init_module,
        libc::SYS_finit_module,
        libc::SYS_delete_module,
        libc::SYS_bpf,
        libc::SYS_userfaultfd,
        libc::SYS_perf_event_open,
        libc::SYS_keyctl,
        libc::SYS_add_key,
        libc::SYS_request_key,
        libc::SYS_process_vm_readv,
        libc::SYS_process_vm_writev,
        libc::SYS_setns,
        libc::SYS_unshare,
        libc::SYS_reboot,
        libc::SYS_swapon,
        libc::SYS_swapoff,
    ];
    if !allow_network {
        blocked.extend([
            libc::SYS_socket,
            libc::SYS_connect,
            libc::SYS_bind,
            libc::SYS_listen,
            libc::SYS_accept,
            libc::SYS_accept4,
            libc::SYS_sendto,
            libc::SYS_sendmsg,
        ]);
    }

    let mut program = vec![
        step(LOAD, ARCH, 0, 0),
        step(SAME, ARCHITECTURE, 1, 0),
        step(ANSWER, libc::SECCOMP_RET_KILL_PROCESS, 0, 0),
        step(LOAD, NUMBER, 0, 0),
    ];
    for nr in blocked {
        program.push(step(SAME, nr as u32, 0, 1));
        program.push(step(
            ANSWER,
            libc::SECCOMP_RET_ERRNO | libc::EPERM as u32,
            0,
            0,
        ));
    }
    if allow_network {
        const AF_UNIX: u32 = libc::AF_UNIX as u32;
        const AF_NETLINK: u32 = libc::AF_NETLINK as u32;
        const AF_PACKET: u32 = libc::AF_PACKET as u32;
        const AF_VSOCK: u32 = 40;
        program.push(step(SAME, libc::SYS_socket as u32, 0, 9));
        program.push(step(LOAD, ARG0, 0, 0));
        for family in [AF_UNIX, AF_NETLINK, AF_PACKET, AF_VSOCK] {
            program.push(step(SAME, family, 0, 1));
            program.push(step(
                ANSWER,
                libc::SECCOMP_RET_ERRNO | libc::EPERM as u32,
                0,
                0,
            ));
        }
    }
    program.push(step(ANSWER, libc::SECCOMP_RET_ALLOW, 0, 0));
    program
}

/// Applies the command-lock seccomp-BPF filter to the current single-threaded process.
pub(crate) fn confine_command_lock(allow_network: bool) -> io::Result<()> {
    let steps = command_lock_filter(allow_network);
    install_bpf_program(&steps)
}
