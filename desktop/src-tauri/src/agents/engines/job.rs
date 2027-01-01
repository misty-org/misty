//! Windows Job Object guard for spawned CLIs.
//!
//! The existing cleanup (`taskkill /PID <pid> /T /F`) walks the live process
//! tree from the direct child down. A grandchild that outlives its parent
//! escapes that walk entirely: claude.exe exits while a PowerShell-tool
//! pwsh.exe is still running, the orphan re-parents to nothing together with
//! its hidden conhost.exe, and every later cleanup finds no tree to walk.
//! Turns accumulate one orphan family each until the machine crawls
//! (thousands of pwsh.exe/conhost.exe reported in the field).
//!
//! A Job Object tracks membership in the kernel instead of by parentage:
//! anything the child spawns joins the job, and with
//! JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE the kernel kills every surviving
//! member the moment our last job handle closes. Normal settle (RunContext
//! drop after `wait()`), Stop/terminal-error teardown, and an app crash all
//! converge on the same sweep, with no pid-reuse hazard.

#![cfg(windows)]

pub(crate) use misty_agents::starts::job::*;
use std::sync::Arc;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

#[cfg(test)]
mod tests {
    use super::*;
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

    #[tokio::test]
    async fn job_close_sweeps_orphaned_grandchild() {
        let mut child = tokio::process::Command::new("cmd")
            .args(["/c", "start /b ping -n 60 127.0.0.1 > NUL"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn cmd child");
        let cmd_pid = child.id().unwrap_or(0);
        let guard = assign_kill_on_close(&child).expect("job assignment succeeds");

        let _ = child.wait().await;
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;

        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        let orphans: std::collections::HashSet<Pid> = sys
            .processes()
            .iter()
            .filter(|(_, p)| p.parent() == Some(Pid::from_u32(cmd_pid)))
            .map(|(pid, _)| *pid)
            .collect();
        assert!(!orphans.is_empty(), "expected a surviving ping grandchild");

        drop(guard);

        let mut alive = orphans;
        for _ in 0..50 {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing(),
            );
            alive.retain(|pid| sys.process(*pid).is_some());
            if alive.is_empty() {
                break;
            }
        }
        assert!(
            alive.is_empty(),
            "kill-on-close job left orphan survivors alive: {alive:?}"
        );
    }
}
