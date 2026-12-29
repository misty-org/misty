//! Windows Job Object + AppContainer ACL trial command-lock sandbox (Milestone 14).
//!
//! Strictly feature-gated by `CommandLockConfig::trial_enabled`:
//! - If `trial_enabled == false`, fails closed immediately with an explicit
//!   `cannot_run_here_reason` and NEVER falls back to unsandboxed execution.
//! - When `trial_enabled == true` on Windows:
//!   - Creates an isolated per-run AppContainer profile and scoped ACL grants:
//!     `Access::Full` ONLY on `project_copy_root`, `scratch_dir`, and per-run
//!     private temp dir; `Access::ReadExecute` ONLY on `readonly_caches`.
//!   - Enforces a Job Object with process-count, memory, CPU, UI restriction
//!     flags, and `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
//!   - Grants NO `privateNetworkClientServer` capability (blocking localhost
//!     and LAN proxies) and NO `internetClient` capability unless
//!     `allow_network == true`.
//!   - Fails closed if any container, ACL, or Job Object setup step fails.

use std::path::{Path, PathBuf};

use crate::files::sandbox::command_lock::CommandLockResult;

/// Default memory ceiling per process inside the Windows trial Job Object (4 GiB).
pub const WINDOWS_TRIAL_PROCESS_MEMORY_BYTES: usize = 4 * 1024 * 1024 * 1024;
/// Default active process ceiling inside the Windows trial Job Object.
pub const WINDOWS_TRIAL_MAX_PROCESSES: u32 = 256;

/// Declarative Windows confinement plan (cross-platform testable).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsCommandLockPlan {
    pub container_name: String,
    pub full_access_paths: Vec<PathBuf>,
    pub read_execute_paths: Vec<PathBuf>,
    pub capabilities: Vec<&'static str>,
    pub process_memory_bytes: usize,
    pub max_processes: u32,
    pub timeout_secs: u64,
}

/// Validates trial gating and constructs the Windows AppContainer + Job plan.
pub fn build_windows_trial_plan(
    trial_enabled: bool,
    project_copy_root: &Path,
    scratch_dir: &Path,
    private_tmp: &Path,
    readonly_caches: &[PathBuf],
    allow_network: bool,
    timeout_secs: u64,
) -> Result<WindowsCommandLockPlan, CommandLockResult> {
    if !trial_enabled {
        return Err(CommandLockResult::cannot_run_here(
            "can't run here: Windows command lock requires enabling the trial feature (`trialEnabled: true`)",
        ));
    }

    let container_name = format!("Misty.CommandLock.{}", uuid::Uuid::new_v4().simple());
    let full_access_paths = vec![
        project_copy_root.to_path_buf(),
        scratch_dir.to_path_buf(),
        private_tmp.to_path_buf(),
    ];
    let read_execute_paths = readonly_caches.to_vec();
    let capabilities = if allow_network {
        // Never add `privateNetworkClientServer` so loopback/LAN proxies stay closed.
        vec!["internetClient"]
    } else {
        Vec::new()
    };

    Ok(WindowsCommandLockPlan {
        container_name,
        full_access_paths,
        read_execute_paths,
        capabilities,
        process_memory_bytes: WINDOWS_TRIAL_PROCESS_MEMORY_BYTES,
        max_processes: WINDOWS_TRIAL_MAX_PROCESSES,
        timeout_secs,
    })
}

#[cfg(windows)]
pub(crate) fn run_windows_locked(
    program: &str,
    args: &[String],
    config: &crate::files::sandbox::command_lock::ValidatedCommandLock,
) -> Result<CommandLockResult, String> {
    use std::ffi::{OsStr, OsString};
    use std::io::Read;
    use std::time::{Duration, Instant};

    use crate::files::sandbox::command_lock::{detect_runtime_cannot_run_here, MAX_CAPTURE_BYTES};
    use crate::files::sandbox::windows::{
        command_line, environment_block, pipe, spawn, system_variables, Access, Capability,
        Container, Job, JobLimits, Launch,
    };

    let private_tmp_guard = tempfile::Builder::new()
        .prefix(".misty-cmd-tmp-")
        .tempdir_in(&config.scratch_dir)
        .map_err(|e| format!("Could not create private temp directory: {e}"))?;
    let private_tmp = private_tmp_guard
        .path()
        .canonicalize()
        .map_err(|e| format!("Could not canonicalize private temp directory: {e}"))?;

    let plan = match build_windows_trial_plan(
        config.trial_enabled,
        &config.project_copy_root,
        &config.scratch_dir,
        &private_tmp,
        &config.readonly_caches,
        !config.network_hosts.is_empty(),
        config.timeout_secs,
    ) {
        Ok(plan) => plan,
        Err(refused) => return Ok(refused),
    };

    let container = Container::open(&plan.container_name)
        .map_err(|e| format!("Windows AppContainer setup failed (failing closed): {e}"))?;

    struct ScopedAclGuard<'a> {
        container: &'a Container,
        container_name: String,
        granted: Vec<PathBuf>,
    }
    impl Drop for ScopedAclGuard<'_> {
        fn drop(&mut self) {
            for path in &self.granted {
                let _ = self.container.forget(path);
            }
            Container::delete(&self.container_name);
        }
    }

    let mut acl_guard = ScopedAclGuard {
        container: &container,
        container_name: plan.container_name.clone(),
        granted: Vec::new(),
    };

    for path in &plan.full_access_paths {
        container
            .grant(path, Access::Full)
            .map_err(|e| format!("Failed to scope Windows ACL on `{}`: {e}", path.display()))?;
        acl_guard.granted.push(path.clone());
    }
    for path in &plan.read_execute_paths {
        container.grant(path, Access::ReadExecute).map_err(|e| {
            format!(
                "Failed to scope read-only Windows ACL on `{}`: {e}",
                path.display()
            )
        })?;
        acl_guard.granted.push(path.clone());
    }

    let mut caps = Vec::with_capacity(plan.capabilities.len());
    for cap_name in &plan.capabilities {
        caps.push(
            Capability::named(cap_name)
                .map_err(|e| format!("Failed to derive capability `{cap_name}`: {e}"))?,
        );
    }
    let cap_refs: Vec<&Capability> = caps.iter().collect();

    let job = Job::new(&JobLimits {
        process_memory: plan.process_memory_bytes,
        process_cpu: Duration::from_secs(plan.timeout_secs.saturating_mul(4)),
        processes: plan.max_processes,
    })
    .map_err(|e| format!("Windows Job Object setup failed (failing closed): {e}"))?;

    let (mut out_read, out_write) =
        pipe().map_err(|e| format!("Could not create stdout pipe: {e}"))?;
    let (mut err_read, err_write) =
        pipe().map_err(|e| format!("Could not create stderr pipe: {e}"))?;

    let mut env_vars: Vec<(OsString, OsString)> = system_variables()
        .into_iter()
        .filter(|(k, _)| {
            !k.eq_ignore_ascii_case("USERPROFILE")
                && !k.eq_ignore_ascii_case("APPDATA")
                && !k.eq_ignore_ascii_case("LOCALAPPDATA")
        })
        .collect();
    if let Some(path_val) = std::env::var_os("PATH") {
        env_vars.push((OsString::from("PATH"), path_val));
    }
    env_vars.push((
        OsString::from("HOME"),
        config.scratch_dir.as_os_str().to_owned(),
    ));
    env_vars.push((
        OsString::from("USERPROFILE"),
        config.scratch_dir.as_os_str().to_owned(),
    ));
    env_vars.push((OsString::from("TEMP"), private_tmp.as_os_str().to_owned()));
    env_vars.push((OsString::from("TMP"), private_tmp.as_os_str().to_owned()));
    env_vars.push((OsString::from("GIT_TERMINAL_PROMPT"), OsString::from("0")));
    env_vars.push((OsString::from("GIT_CONFIG_NOSYSTEM"), OsString::from("1")));
    env_vars.extend(
        config
            .env
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value))),
    );

    let app_path = PathBuf::from(program);
    let cmd_line = command_line(
        std::iter::once(app_path.as_os_str())
            .chain(args.iter().map(|arg| OsStr::new(arg.as_str()))),
    );
    let env_block = environment_block(env_vars);

    let process = spawn(&Launch {
        application: &app_path,
        command_line: &cmd_line,
        environment: &env_block,
        directory: &config.work_dir,
        stdin: None,
        stdout: &out_write,
        stderr: &err_write,
        container: &container,
        capabilities: &cap_refs,
        job: &job,
    })?;
    drop(out_write);
    drop(err_write);

    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out_read
            .by_ref()
            .take(MAX_CAPTURE_BYTES as u64)
            .read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = err_read
            .by_ref()
            .take(MAX_CAPTURE_BYTES as u64)
            .read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });

    let deadline = Instant::now() + Duration::from_secs(plan.timeout_secs);
    let mut timed_out = false;
    let exit_code = loop {
        if let Some(code) = process.wait(Duration::from_millis(20)) {
            break code as i32;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            job.terminate();
            break 124;
        }
    };

    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    let cannot_run_here_reason = if timed_out {
        None
    } else {
        detect_runtime_cannot_run_here(&stderr, exit_code)
    };

    drop(acl_guard);
    Ok(CommandLockResult {
        exit_code,
        stdout,
        stderr,
        timed_out,
        cannot_run_here_reason,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_command_lock_fails_closed_when_trial_disabled() {
        let res = build_windows_trial_plan(
            false,
            Path::new("C:/proj"),
            Path::new("C:/scratch"),
            Path::new("C:/scratch/tmp"),
            &[],
            false,
            60,
        );
        let err = res.unwrap_err();
        assert_eq!(err.exit_code, 126);
        assert!(err
            .cannot_run_here_reason
            .as_deref()
            .is_some_and(|r| r.contains("trial")));
    }

    #[test]
    fn windows_trial_plan_never_grants_private_network_capability() {
        let plan = build_windows_trial_plan(
            true,
            Path::new("C:/proj"),
            Path::new("C:/scratch"),
            Path::new("C:/scratch/tmp"),
            &[PathBuf::from("C:/cache")],
            true,
            60,
        )
        .unwrap();
        assert_eq!(plan.capabilities, vec!["internetClient"]);
        assert!(!plan.capabilities.contains(&"privateNetworkClientServer"));
        assert_eq!(plan.full_access_paths.len(), 3);
        assert_eq!(plan.read_execute_paths, vec![PathBuf::from("C:/cache")]);

        let offline = build_windows_trial_plan(
            true,
            Path::new("C:/proj"),
            Path::new("C:/scratch"),
            Path::new("C:/scratch/tmp"),
            &[],
            false,
            60,
        )
        .unwrap();
        assert!(offline.capabilities.is_empty());
    }
}
