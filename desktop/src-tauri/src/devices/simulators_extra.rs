//! Extra simulator capabilities:
//! - Type text, boot cloned copy, idle auto power-off policy
//! - Simulator settings (appearance, text size, accessibility, location, app permissions, push notification)
//! - Active agent activity tracking for the simulator badge.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{LazyLock, Mutex};

use misty_core::clock::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Webview};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulatorAgentActivity {
    pub udid: String,
    pub agent_label: String,
    pub action: String,
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulatorIdlePolicy {
    /// Minutes of inactivity before shutting down booted simulators; `None` disables idle power-off.
    pub idle_minutes: Option<u32>,
}

static LAST_ACTIVITY: LazyLock<Mutex<HashMap<String, i64>>> = LazyLock::new(Mutex::default);
static AGENT_ACTIVITY: LazyLock<Mutex<HashMap<String, SimulatorAgentActivity>>> =
    LazyLock::new(Mutex::default);
static IDLE_WATCHER_STARTED: LazyLock<Mutex<bool>> = LazyLock::new(|| Mutex::new(false));

fn idle_policy_path() -> Option<PathBuf> {
    misty_core::files::paths::misty_home_dir().map(|h| h.join("simulator_idle_policy.json"))
}

pub fn read_idle_policy() -> SimulatorIdlePolicy {
    idle_policy_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<SimulatorIdlePolicy>(&raw).ok())
        .unwrap_or_default()
}

fn write_idle_policy(policy: &SimulatorIdlePolicy) -> Result<(), String> {
    let Some(path) = idle_policy_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(policy).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn touch_simulator_activity(device_id: &str) {
    LAST_ACTIVITY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(device_id.to_owned(), now_ms());
}

pub fn note_agent_simulator_action(
    app: Option<&AppHandle>,
    udid: &str,
    agent_label: &str,
    action: &str,
) {
    touch_simulator_activity(udid);
    let activity = SimulatorAgentActivity {
        udid: udid.to_owned(),
        agent_label: agent_label.to_owned(),
        action: action.to_owned(),
        timestamp_ms: now_ms(),
    };
    AGENT_ACTIVITY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(udid.to_owned(), activity.clone());
    if let Some(app) = app {
        let _ = app.emit("misty:simulator-agent-activity", &activity);
    }
}

pub fn ensure_idle_watcher() {
    let mut started = IDLE_WATCHER_STARTED
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if *started {
        return;
    }
    *started = true;
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
        let Some(mins) = read_idle_policy().idle_minutes.filter(|&m| m >= 1) else {
            continue;
        };
        let cutoff = now_ms() - (mins as i64) * 60_000;
        let stale: Vec<String> = {
            let map = LAST_ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
            map.iter()
                .filter(|(_, ts)| **ts > 0 && **ts < cutoff)
                .map(|(id, _)| id.clone())
                .collect()
        };
        for id in stale {
            if id.starts_with("emulator-") {
                let _ = Command::new("adb")
                    .args(["-s", &id, "emu", "kill"])
                    .output();
            } else {
                #[cfg(target_os = "macos")]
                {
                    let _ = Command::new("xcrun")
                        .args(["simctl", "shutdown", &id])
                        .output();
                }
            }
            LAST_ACTIVITY
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
        }
    });
}

pub(crate) fn valid_id(id: &str) -> Result<&str, String> {
    let trimmed = id.trim();
    if trimmed.is_empty()
        || trimmed.len() > 255
        || trimmed.starts_with('-')
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
    {
        return Err("Invalid simulator device ID.".into());
    }
    Ok(trimmed)
}

pub(crate) fn valid_bundle_or_service<'a>(raw: &'a str, label: &str) -> Result<&'a str, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 255
        || trimmed.starts_with('.')
        || trimmed.ends_with('.')
        || trimmed.contains("..")
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
    {
        return Err(format!("Invalid {label}."));
    }
    Ok(trimmed)
}

/// Quotes an argument as a single POSIX shell literal so `adb shell` never interprets
/// spaces, semicolons, pipes, quotes, `$()`, or backticks.
pub(crate) fn posix_single_quote(raw: &str) -> String {
    format!("'{}'", raw.replace('\'', "'\\''"))
}

fn run_checked(program: &str, args: &[&str], label: &str) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("{label}: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("{label} exited with {}", out.status)
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[tauri::command]
pub async fn devices_simulator_type_text(
    webview: Webview,
    platform: String,
    device_id: String,
    text: String,
) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    let id = valid_id(&device_id)?.to_owned();
    if text.is_empty() || text.len() > 2048 || text.contains(['\0', '\r', '\n']) {
        return Err("Enter single-line text up to 2048 characters.".into());
    }
    touch_simulator_activity(&id);
    tokio::task::spawn_blocking(move || {
        if platform == "ios_simulator" {
            if let Ok(idb) = which::which("idb") {
                return run_checked(
                    &idb.to_string_lossy(),
                    &["ui", "text", "--udid", &id, &text],
                    "iOS Simulator text input",
                );
            }
            // Fallback: copy to simulator pasteboard so user/agent can paste immediately.
            let mut child = Command::new("xcrun")
                .args(["simctl", "pbcopy", &id])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("Couldn't copy text to iOS Simulator: {e}"))?;
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(text.as_bytes());
            }
            let status = child.wait().map_err(|e| e.to_string())?;
            if status.success() {
                return Ok(
                    "Copied text to the iOS Simulator clipboard (install `idb` for direct keystroke typing)."
                        .into(),
                );
            }
            return Err("Couldn't send text to iOS Simulator.".into());
        }
        // Android emulator / device: encode spaces as `%s` and POSIX-single-quote for `adb shell`.
        let quoted = posix_single_quote(&text.replace(' ', "%s"));
        run_checked(
            "adb",
            &["-s", &id, "shell", "input", "text", &quoted],
            "Android text input",
        )?;
        Ok("Typed text on Android device.".into())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn devices_simulator_clone_boot(
    webview: Webview,
    platform: String,
    device_id: String,
    copy_name: Option<String>,
) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    let id = valid_id(&device_id)?.to_owned();
    touch_simulator_activity(&id);
    ensure_idle_watcher();
    tokio::task::spawn_blocking(move || {
        if platform == "ios_simulator" {
            let name = copy_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 80)
                .unwrap_or("Misty Simulator Copy");
            let cloned_udid = run_checked(
                "xcrun",
                &["simctl", "clone", &id, name],
                "Clone iOS Simulator",
            )?;
            let cloned = cloned_udid.trim().to_owned();
            if !cloned.is_empty() {
                let _ = run_checked(
                    "xcrun",
                    &["simctl", "boot", &cloned],
                    "Boot cloned simulator",
                );
                touch_simulator_activity(&cloned);
                return Ok(cloned);
            }
            return Err("Simulator clone did not return a device UDID.".into());
        }
        Err(
            "Cloning a separate simulator copy is currently supported for iOS Simulators on macOS."
                .into(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn devices_simulator_idle_policy_get(webview: Webview) -> Result<SimulatorIdlePolicy, String> {
    crate::project::person_window(&webview)?;
    ensure_idle_watcher();
    Ok(read_idle_policy())
}

#[tauri::command]
pub fn devices_simulator_idle_policy_set(
    webview: Webview,
    idle_minutes: Option<u32>,
) -> Result<SimulatorIdlePolicy, String> {
    crate::project::person_window(&webview)?;
    let policy = SimulatorIdlePolicy {
        idle_minutes: idle_minutes.map(|m| m.clamp(1, 240)),
    };
    write_idle_policy(&policy)?;
    ensure_idle_watcher();
    Ok(policy)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulatorSettingsRequest {
    pub platform: String,
    pub device_id: String,
    pub appearance: Option<String>,
    pub text_size: Option<String>,
    pub increase_contrast: Option<bool>,
    pub reduce_motion: Option<bool>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub permission_bundle_id: Option<String>,
    pub permission_service: Option<String>,
    pub permission_action: Option<String>,
}

#[tauri::command]
pub async fn devices_simulator_settings_apply(
    webview: Webview,
    request: SimulatorSettingsRequest,
) -> Result<Vec<String>, String> {
    crate::project::person_window(&webview)?;
    let id = valid_id(&request.device_id)?.to_owned();
    touch_simulator_activity(&id);
    tokio::task::spawn_blocking(move || {
        let mut applied = Vec::new();
        let is_ios = request.platform == "ios_simulator";

        if let Some(ref appearance) = request.appearance {
            let mode = appearance.trim().to_ascii_lowercase();
            if mode == "dark" || mode == "light" {
                if is_ios {
                    run_checked(
                        "xcrun",
                        &["simctl", "ui", &id, "appearance", &mode],
                        "Appearance",
                    )?;
                } else {
                    let night = if mode == "dark" { "yes" } else { "no" };
                    run_checked(
                        "adb",
                        &["-s", &id, "shell", "cmd", "uimode", "night", night],
                        "Appearance",
                    )?;
                }
                applied.push(format!("Appearance: {mode}"));
            }
        }

        if let Some(ref size) = request.text_size {
            let clean = size.trim();
            if !clean.is_empty()
                && clean.len() <= 64
                && !clean.starts_with('-')
                && clean
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                if is_ios {
                    run_checked(
                        "xcrun",
                        &["simctl", "ui", &id, "content_size", clean],
                        "Text size",
                    )?;
                } else {
                    let scale = match clean {
                        "small" | "extra-small" => "0.85",
                        "large" | "extra-large" => "1.15",
                        "extra-extra-large" | "accessibility-large" => "1.3",
                        _ => "1.0",
                    };
                    run_checked(
                        "adb",
                        &[
                            "-s",
                            &id,
                            "shell",
                            "settings",
                            "put",
                            "system",
                            "font_scale",
                            scale,
                        ],
                        "Text size",
                    )?;
                }
                applied.push(format!("Text size: {clean}"));
            }
        }

        if let Some(contrast) = request.increase_contrast {
            if is_ios {
                let state = if contrast { "enabled" } else { "disabled" };
                run_checked(
                    "xcrun",
                    &["simctl", "ui", &id, "increase_contrast", state],
                    "Increase contrast",
                )?;
                applied.push(format!("Increase contrast: {state}"));
            }
        }

        if let Some(reduce) = request.reduce_motion {
            if !is_ios {
                let scale = if reduce { "0" } else { "1" };
                run_checked(
                    "adb",
                    &[
                        "-s",
                        &id,
                        "shell",
                        "settings",
                        "put",
                        "global",
                        "animator_duration_scale",
                        scale,
                    ],
                    "Reduce motion",
                )?;
                applied.push(format!(
                    "Reduce motion: {}",
                    if reduce { "on" } else { "off" }
                ));
            }
        }

        if let (Some(lat), Some(lng)) = (request.latitude, request.longitude) {
            if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lng) {
                if is_ios {
                    let coords = format!("{lat:.6},{lng:.6}");
                    run_checked(
                        "xcrun",
                        &["simctl", "location", &id, "set", &coords],
                        "Location",
                    )?;
                } else {
                    let lng_s = format!("{lng:.6}");
                    let lat_s = format!("{lat:.6}");
                    run_checked(
                        "adb",
                        &["-s", &id, "emu", "geo", "fix", &lng_s, &lat_s],
                        "Location",
                    )?;
                }
                applied.push(format!("Location: {lat:.4}, {lng:.4}"));
            }
        }

        if let (Some(bundle), Some(service), Some(action)) = (
            request
                .permission_bundle_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
            request
                .permission_service
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
            request
                .permission_action
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
        ) {
            if !matches!(action, "grant" | "revoke" | "reset") {
                return Err("Permission action must be grant, revoke, or reset.".into());
            }
            let bundle = valid_bundle_or_service(bundle, "app bundle or package identifier")?;
            let service = valid_bundle_or_service(service, "permission service")?;
            if is_ios {
                run_checked(
                    "xcrun",
                    &["simctl", "privacy", &id, action, service, bundle],
                    "App permission",
                )?;
            } else if action == "grant" || action == "revoke" {
                run_checked(
                    "adb",
                    &["-s", &id, "shell", "pm", action, bundle, service],
                    "App permission",
                )?;
            }
            applied.push(format!("Permission {action} {service} for {bundle}"));
        }

        Ok(applied)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn devices_simulator_send_push(
    webview: Webview,
    platform: String,
    device_id: String,
    bundle_id: String,
    title: String,
    body: String,
) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    let id = valid_id(&device_id)?.to_owned();
    let bundle =
        valid_bundle_or_service(&bundle_id, "app bundle or package identifier")?.to_owned();
    if !bundle.contains('.') {
        return Err("Enter a valid app bundle or package identifier.".into());
    }
    let clean_title = title.trim().to_owned();
    let clean_body = body.trim().to_owned();
    if clean_title.len() > 512
        || clean_body.len() > 2048
        || clean_title.contains(['\0', '\r', '\n'])
        || clean_body.contains(['\0', '\r', '\n'])
    {
        return Err("Notification title and body must be single-line text.".into());
    }
    touch_simulator_activity(&id);
    tokio::task::spawn_blocking(move || {
        if platform == "ios_simulator" {
            let payload = json!({
                "aps": {
                    "alert": {
                        "title": clean_title,
                        "body": clean_body,
                    },
                    "sound": "default"
                }
            });
            let tmp = std::env::temp_dir()
                .join(format!("misty-push-{}.apns", uuid::Uuid::new_v4().simple()));
            std::fs::write(&tmp, payload.to_string())
                .map_err(|e| format!("Couldn't prepare push payload: {e}"))?;
            let tmp_str = tmp.to_string_lossy().into_owned();
            let res = run_checked(
                "xcrun",
                &["simctl", "push", &id, &bundle, &tmp_str],
                "Send push",
            );
            let _ = std::fs::remove_file(&tmp);
            res?;
            return Ok(format!("Sent simulated push notification to {bundle}."));
        }
        let quoted_title = posix_single_quote(&clean_title);
        let quoted_body = posix_single_quote(&clean_body);
        run_checked(
            "adb",
            &[
                "-s",
                &id,
                "shell",
                "cmd",
                "notification",
                "post",
                "-t",
                &quoted_title,
                "misty_sim_push",
                &quoted_body,
            ],
            "Send Android notification",
        )?;
        Ok(format!("Sent simulated notification to {id}."))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn devices_simulator_agent_activity(
    webview: Webview,
) -> Result<Vec<SimulatorAgentActivity>, String> {
    crate::project::person_window(&webview)?;
    let cutoff = now_ms() - 120_000;
    let map = AGENT_ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
    Ok(map
        .values()
        .filter(|a| a.timestamp_ms >= cutoff)
        .cloned()
        .collect())
}
