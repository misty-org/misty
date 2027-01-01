// The engine CLIs' lifecycle in Settings › Engines and first run: the local version (`<cli>
// --version`), whether the person is signed in, asked of the CLI itself (Misty never opens a CLI's
// credential files), and signing in through the CLI's own login in a terminal (`sign_in.rs`).
//
// Misty never downloads, installs, updates or removes an engine. The person gets each CLI from its
// maker's own page, and Misty looks for it (`engine_bin`) in its own folder and on the PATH.
//
// Probes run only when asked (a page opened, refresh pressed), never on a timer: each one starts a
// process.

#[cfg(test)]
pub(crate) use misty_agents::starts::config::cli_lifecycle::*;
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use super::support;
use crate::config::engine_support::paths::own_copy_env;

pub mod sign_in;

const CLI_VERSION_TIMEOUT: Duration = Duration::from_secs(10);
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(15);
const CAPTURE_CAP_BYTES: usize = 1024 * 1024;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CliVersionStatus {
    pub engine: String,
    pub installed: bool,
    pub local_version: Option<String>,
}

pub fn engine_bin(engine: &str) -> String {
    let settings = crate::config::engine_support::settings::read_settings().unwrap_or_default();
    let overridden = settings
        .bin_override(engine)
        .is_some_and(|path| !path.trim().is_empty())
        || (engine == "codex" && settings.codex_home.is_some());
    if overridden {
        return (crate::config::host::host().engine_bin)(&settings, engine);
    }
    if let Some(managed) = crate::engines::cli_manage::managed_binary_path(engine) {
        return managed.to_string_lossy().into_owned();
    }
    let binary_name = crate::engines::cli_binary_name(engine);
    support::find_program(binary_name)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| binary_name.to_string())
}

pub fn command_for_binary(bin: &str) -> Command {
    #[cfg(windows)]
    let mut command = {
        let wrapper = std::path::Path::new(bin)
            .extension()
            .and_then(|ending| ending.to_str())
            .is_some_and(|ending| {
                ending.eq_ignore_ascii_case("cmd") || ending.eq_ignore_ascii_case("bat")
            });
        if wrapper {
            let mut command = Command::new("cmd");
            command.arg("/c").arg(bin);
            command
        } else {
            Command::new(bin)
        }
    };
    #[cfg(not(windows))]
    let mut command = Command::new(bin);
    command.envs(support::child_env()).envs(own_copy_env(bin));
    command
}

pub struct CliProbe {
    pub installed: bool,
    pub version: Option<String>,
}

pub async fn probe_local_version(bin: &str) -> CliProbe {
    let mut command = command_for_binary(bin);
    command.arg("--version");
    let output = match run_capture(&mut command, CLI_VERSION_TIMEOUT).await {
        Ok(output) => output,
        Err(_) => {
            return CliProbe {
                installed: false,
                version: None,
            }
        }
    };
    let version = output
        .stdout
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string);
    CliProbe {
        installed: true,
        version,
    }
}

fn checked_engine(engine: &str) -> Result<String, String> {
    super::channels::checked_engine(engine)
}

#[tauri::command]
pub async fn engine_cli_status(engine: String) -> Result<CliVersionStatus, String> {
    let engine = checked_engine(&engine)?;
    let bin = engine_bin(&engine);
    let local = probe_local_version(&bin).await;
    Ok(CliVersionStatus {
        engine,
        installed: local.installed,
        local_version: local.version,
    })
}

pub struct ProcOutput {
    pub status: Option<std::process::ExitStatus>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

pub async fn run_capture(command: &mut Command, limit: Duration) -> Result<ProcOutput, String> {
    run_capture_capped(command, limit, CAPTURE_CAP_BYTES).await
}

pub async fn run_capture_capped(
    command: &mut Command,
    limit: Duration,
    cap: usize,
) -> Result<ProcOutput, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    support::hide_console_tokio(command);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let pid = child.id();
    #[cfg(windows)]
    let _tree_guard = job::assign_kill_on_close(&child);
    let stdout = child.stdout.take().map(|pipe| spawn_read_all(pipe, cap));
    let stderr = child.stderr.take().map(|pipe| spawn_read_all(pipe, cap));
    let (status, timed_out) = match timeout(limit, child.wait()).await {
        Ok(Ok(status)) => (Some(status), false),
        Ok(Err(e)) => return Err(e.to_string()),
        Err(_) => {
            if let Some(pid) = pid {
                support::kill_process_group(pid);
            }
            let _ = child.start_kill();
            let _ = child.wait().await;
            (None, true)
        }
    };
    #[cfg(unix)]
    if let Some(pid) = pid.filter(|p| *p != 0) {
        support::kill_process_group(pid);
    }
    let stdout = match stdout {
        Some(handle) => handle.await.unwrap_or_default(),
        None => String::new(),
    };
    let stderr = match stderr {
        Some(handle) => handle.await.unwrap_or_default(),
        None => String::new(),
    };
    Ok(ProcOutput {
        status,
        stdout,
        stderr,
        timed_out,
    })
}

fn spawn_read_all<R: AsyncRead + Unpin + Send + 'static>(
    pipe: R,
    cap: usize,
) -> JoinHandle<String> {
    tokio::spawn(async move {
        let mut taken = pipe.take((cap + 1) as u64);
        let mut bytes = Vec::new();
        let _ = taken.read_to_end(&mut bytes).await;
        let _ = tokio::io::copy(&mut taken.into_inner(), &mut tokio::io::sink()).await;
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CliSignInStatus {
    pub engine: String,
    pub installed: bool,
    pub signed_in: Option<bool>,
    pub detail: Option<String>,
}

fn sign_in_status_args(engine: &str) -> Option<&'static [&'static str]> {
    match engine {
        "claude" => Some(&["auth", "status"]),
        "codex" => Some(&["login", "status"]),
        "grok" => Some(&["models"]),
        _ => None,
    }
}

fn parse_sign_in(output: &ProcOutput) -> (Option<bool>, Option<String>) {
    let text = format!("{}\n{}", output.stdout, output.stderr);
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('{'))
        .collect();
    let detail = lines
        .iter()
        .find(|line| {
            let lower = line.to_ascii_lowercase();
            ["account", "logged", "signed", "authenticated"]
                .iter()
                .any(|word| lower.contains(word))
        })
        .or(lines.first())
        .map(|line| line.chars().take(200).collect::<String>());
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(output.stdout.trim()) {
        if let Some(logged_in) = value.get("loggedIn").and_then(serde_json::Value::as_bool) {
            let detail = value
                .get("email")
                .or_else(|| value.get("authMethod"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
                .or(detail);
            return (Some(logged_in), detail);
        }
    }
    let lower = text.to_ascii_lowercase();
    if ["not logged in", "not signed in", "not authenticated"]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return (Some(false), detail);
    }
    match output.status {
        Some(status) => (Some(status.success()), detail),
        None => (None, detail),
    }
}

fn agy_sign_in() -> (Option<bool>, Option<String>) {
    let signed_in = crate::config::engine_support::settings::signed_in_here("agy");
    (Some(signed_in), None)
}

#[tauri::command]
pub async fn engine_cli_signed_in(engine: String) -> Result<CliSignInStatus, String> {
    let engine = checked_engine(&engine)?;
    let bin = engine_bin(&engine);
    let known = match engine.as_str() {
        "agy" => Some(agy_sign_in()),
        _ => sign_in::remembered_sign_in(&engine),
    };
    if let Some((signed_in, detail)) = known {
        let installed = probe_local_version(&bin).await.installed;
        return Ok(CliSignInStatus {
            engine,
            installed,
            signed_in: installed.then_some(signed_in).flatten(),
            detail,
        });
    }
    let Some(args) = sign_in_status_args(&engine) else {
        let installed = probe_local_version(&bin).await.installed;
        return Ok(CliSignInStatus {
            engine,
            installed,
            signed_in: None,
            detail: None,
        });
    };
    let mut command = command_for_binary(&bin);
    command.args(args);
    let Ok(output) = run_capture(&mut command, SIGN_IN_TIMEOUT).await else {
        return Ok(CliSignInStatus {
            engine,
            installed: false,
            signed_in: None,
            detail: None,
        });
    };
    let (signed_in, detail) = if output.timed_out {
        (None, None)
    } else {
        parse_sign_in(&output)
    };
    Ok(CliSignInStatus {
        engine,
        installed: true,
        signed_in,
        detail,
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "process_tests.rs"]
mod process_tests;
