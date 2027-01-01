//! What another device asks about this computer itself: its version and updates, its environment file, what listens on
//! its ports, its simulators, and what changed in an agent's folder.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use misty_core::protocol::update_policy::{HostUpdatePolicy, HostUpdateStatus};
use misty_core::protocol::{HostEnvironmentApplyResult, HostEnvironmentSummary, Reply};
use serde_json::{json, Value};

use super::remote_control_dispatch::failed;
use super::RemoteControl;
use crate::host::environment;
use crate::host::projects::project_folders::Refusal;
use crate::host::runs::processes::hide_console;

const MAX_LIST_ENTRIES: usize = 500;
const MAX_DIFF_BYTES: usize = 128 * 1024;
#[cfg(any(unix, windows))]
const MOST_PORTS: usize = 50;

/// What a program printed, or nothing when it isn't there or failed.
fn printed(program: &str, args: &[&str]) -> Option<Vec<u8>> {
    let out = hide_console(&mut Command::new(program))
        .args(args)
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// What isn't committed yet in a folder an agent works in.
pub(super) fn changes_in(folder: &Path) -> Result<Value, Refusal> {
    let git = match crate::host::projects::git::info(folder).map_err(failed)? {
        Reply::Git(Some(info)) => json!({
            "repo_name": info.repo_name,
            "branch": info.branch,
            "ahead": info.ahead,
            "behind": info.behind,
        }),
        _ => Value::Null,
    };
    let said = |args: &[&str]| {
        let at = folder.to_string_lossy();
        printed("git", &[&["-C", at.as_ref()], args].concat()).unwrap_or_default()
    };
    let files: Vec<Value> = String::from_utf8_lossy(&said(&["status", "--porcelain=v1", "-uall"]))
        .lines()
        .take(MAX_LIST_ENTRIES)
        .filter(|line| line.len() >= 4)
        .map(|line| json!({ "status": line[..2].trim(), "path": line[3..].trim() }))
        .collect();
    let diff = said(&["diff", "--no-color"]);
    let shown = &diff[..diff.len().min(MAX_DIFF_BYTES)];
    Ok(json!({
        "git": git,
        "files": files,
        "diff": String::from_utf8_lossy(shown),
        "truncated": shown.len() < diff.len(),
    }))
}

pub(super) fn info(host_dir: &Path) -> Value {
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "host_dir": host_dir.display().to_string(),
        "update_policy": HostUpdatePolicy::load(),
        "update_status": HostUpdateStatus::load(),
    })
}

/// Saves how this program updates itself. Answers it, and whether to look for an update in any case.
pub(super) fn update_policy_from(args: &Value) -> Result<(HostUpdatePolicy, bool), Refusal> {
    let text = |key: &str| args[key].as_str().unwrap_or_default().to_owned();
    let force = args["force"] == true;
    let policy = HostUpdatePolicy {
        auto_update: args["auto_update"].as_bool().unwrap_or(true),
        channel: args["channel"].as_str().unwrap_or("stable").to_owned(),
        pinned_version: text("pinned_version"),
        deferred_until: text("deferred_until"),
        force_requested_at: force.then(|| chrono::Utc::now().to_rfc3339()),
    }
    .normalized();
    policy
        .save()
        .map_err(|why| failed(format!("Could not save update policy: {why}")))?;
    Ok((policy, force))
}

/// Whether there is a newer version this policy lets the program take.
pub(super) async fn check_release(policy: &HostUpdatePolicy, force: bool) -> HostUpdateStatus {
    let (now, current) = (chrono::Utc::now(), env!("CARGO_PKG_VERSION"));
    let (status, available_version, error) =
        if let Some(reason) = policy.should_skip_check(now, current, force) {
            (reason, None, None)
        } else {
            match newest_release(policy, current).await {
                Ok(newest)
                    if newest.is_empty()
                        || newest.trim_start_matches('v') == current.trim_start_matches('v') =>
                {
                    ("current", None, None)
                }
                Ok(newest) if policy.allows_target_version(&newest) => {
                    ("available", Some(newest), None)
                }
                Ok(newest) => ("pinned_mismatch", Some(newest), None),
                Err(why) => ("error", None, Some(why)),
            }
        };
    HostUpdateStatus {
        last_checked_at: Some(chrono::Utc::now().to_rfc3339()),
        available_version,
        status: status.to_owned(),
        error,
    }
}

async fn newest_release(policy: &HostUpdatePolicy, current: &str) -> Result<String, String> {
    let answer = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(format!("Misty/{current}"))
        .build()
        .map_err(|why| why.to_string())?
        .get(policy.manifest_url())
        .header("X-Misty-Release-Channel", &policy.channel)
        .send()
        .await
        .map_err(|why| format!("Update check failed: {why}"))?;
    if !answer.status().is_success() {
        let status = answer.status().as_u16();
        return Err(format!("Release check returned HTTP {status}"));
    }
    let manifest: Value = answer
        .json()
        .await
        .map_err(|why| format!("Invalid release manifest: {why}"))?;
    Ok(manifest["version"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_owned())
}

/// The programs that wait for connections.
#[cfg(unix)]
pub(super) fn ports() -> Vec<Value> {
    // It ends with an error when it couldn't look at every process, and still says what it saw.
    let listed = hide_console(&mut Command::new("lsof"))
        .args(["-nP", "-iTCP", "-sTCP:LISTEN"])
        .output()
        .map(|out| out.stdout)
        .unwrap_or_default();
    String::from_utf8_lossy(&listed)
        .lines()
        .skip(1)
        .take(MOST_PORTS)
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            let address = *cols.get(8)?;
            let port: u16 = address.rsplit(':').next()?.parse().ok()?;
            Some(json!({
                "process": cols[0],
                "pid": cols[1].parse::<u32>().unwrap_or(0),
                "port": port,
                "address": address,
            }))
        })
        .collect()
}

#[cfg(windows)]
pub(super) fn ports() -> Vec<Value> {
    let tasks = printed("tasklist", &["/FO", "CSV", "/NH"]).unwrap_or_default();
    let names: std::collections::HashMap<u32, String> = String::from_utf8_lossy(&tasks)
        .lines()
        .filter_map(|line| {
            let mut parts = line
                .split("\",\"")
                .map(|part| part.trim().trim_matches('"'));
            let name = parts.next().filter(|name| !name.is_empty())?;
            Some((parts.next()?.parse().ok()?, name.to_owned()))
        })
        .collect();
    let listed = printed("netstat", &["-ano"]).unwrap_or_default();
    // `TCP    0.0.0.0:3000    0.0.0.0:0    LISTENING    1234`, or `[::]:3000` for IPv6.
    String::from_utf8_lossy(&listed)
        .lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 5
                || !cols[0].eq_ignore_ascii_case("TCP")
                || !cols[3].eq_ignore_ascii_case("LISTENING")
            {
                return None;
            }
            let (_, port) = cols[1].rsplit_once(':')?;
            let port: u16 = port.parse().ok()?;
            let pid = cols[4].parse::<u32>().unwrap_or(0);
            Some(json!({
                "process": names.get(&pid).map_or("unknown", String::as_str),
                "pid": pid,
                "port": port,
                "address": cols[1],
            }))
        })
        .take(MOST_PORTS)
        .collect()
}

/// The simulators and Android devices that are on.
pub(super) fn simulators() -> Vec<Value> {
    let mut on = Vec::new();
    #[cfg(target_os = "macos")]
    if let Some(parsed) = printed("xcrun", &["simctl", "list", "devices", "booted", "--json"])
        .and_then(|out| serde_json::from_slice::<Value>(&out).ok())
    {
        let all = parsed["devices"]
            .as_object()
            .into_iter()
            .flat_map(|all| all.values());
        on.extend(
            all.flat_map(|list| list.as_array().into_iter().flatten())
                .filter(|device| device["state"] == "Booted")
                .map(|device| {
                    json!({
                        "id": device["udid"].as_str().unwrap_or(""),
                        "name": device["name"].as_str().unwrap_or("iOS Simulator"),
                        "platform": "iOS",
                        "state": "Booted",
                    })
                }),
        );
    }
    let listed = printed("adb", &["devices", "-l"]).unwrap_or_default();
    for line in String::from_utf8_lossy(&listed).lines().skip(1) {
        let mut cols = line.split_whitespace();
        if let (Some(id), Some("device")) = (cols.next(), cols.next()) {
            on.push(json!({ "id": id, "name": id, "platform": "Android", "state": "Online" }));
        }
    }
    on
}

impl RemoteControl {
    fn environment_file(&self) -> PathBuf {
        environment::environment_toml_path()
            .unwrap_or_else(|| self.host_dir.join("environment.toml"))
    }

    pub(crate) fn environment_summary(&self, id: &str, name: &str) -> HostEnvironmentSummary {
        environment::load_summary_at(&self.environment_file(), id, name)
    }

    /// Saves an environment file, as far as this computer's own limits let it.
    pub(crate) fn apply_environment(
        &self,
        toml: &str,
    ) -> Result<HostEnvironmentApplyResult, Refusal> {
        let parsed = environment::parse_environment_toml(toml).map_err(|why| ("invalid", why))?;
        let path = self.environment_file();
        let result = environment::intersect_with_host_policy(
            &parsed,
            path.to_string_lossy().into_owned(),
            &self.authorized_root_strings(),
            self.host_max_approval_policy(),
        );
        if result.accepted {
            environment::save_environment_toml(&path, &parsed).map_err(failed)?;
        }
        Ok(result)
    }

    /// Starts this program again, once the answer is on its way.
    pub(super) fn restart_program(&self) {
        let paths = crate::host::terminal::session::active();
        let exe = std::env::current_exe().ok();
        self.runtime.spawn(async move {
            // Allow the JSON reply frame to flush back to the requester before restarting.
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            if let (Some(paths), Some(exe)) = (paths, exe) {
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                {
                    if let Err(err) = misty_core::protocol::login_item::restart(&paths, &exe) {
                        tracing::warn!(
                            %err,
                            "service supervisor restart failed; exiting with code 75 for restart"
                        );
                        std::process::exit(75);
                    }
                    return;
                }
                #[cfg(windows)]
                {
                    let _ = misty_core::protocol::login_item::start_program(&paths, &exe);
                    std::process::exit(75);
                }
            }
            // Fallback when active session paths aren't set: exit non-zero so launchd/systemd restarts.
            std::process::exit(75);
        });
    }
}
