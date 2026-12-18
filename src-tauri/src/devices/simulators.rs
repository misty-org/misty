mod controls;
pub(crate) mod serve_sim;
pub(crate) mod stream;

use base64::Engine as _;
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulatorDevice {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub state: String,
    pub runtime: String,
    #[serde(default)]
    pub supports_touch: bool,
    #[serde(default)]
    pub supports_navigation: bool,
    #[serde(default)]
    pub supports_frame_preview: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serve_sim_installed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_device_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDeviceRelayRequest {
    pub host_device_id: String,
    pub platform: String,
    pub device_id: String,
    pub action: String,
    #[serde(default)]
    pub value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDeviceRelayResponse {
    pub host_device_id: String,
    pub queued: bool,
    pub action: String,
    pub result: Option<String>,
    pub message: String,
}

#[cfg(target_os = "macos")]
fn detect_physical_ios_devices(devices: &mut Vec<SimulatorDevice>) {
    let tmp_path = std::env::temp_dir().join(format!(
        "misty-devicectl-{}.json",
        uuid::Uuid::new_v4().simple()
    ));
    let tmp_str = tmp_path.to_string_lossy().into_owned();
    let status = Command::new("xcrun")
        .args(["devicectl", "list", "devices", "--json-output", &tmp_str])
        .output();
    if let Ok(output) = status {
        if output.status.success() {
            if let Ok(bytes) = std::fs::read(&tmp_path) {
                if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                    if let Some(arr) = val["result"]["devices"].as_array() {
                        for item in arr {
                            let id = item["identifier"]
                                .as_str()
                                .or_else(|| item["hardwareProperties"]["udid"].as_str())
                                .unwrap_or("");
                            let name = item["deviceProperties"]["name"]
                                .as_str()
                                .unwrap_or("iOS Device");
                            if id.is_empty() {
                                continue;
                            }
                            let tunnel = item["connectionProperties"]["tunnelState"]
                                .as_str()
                                .unwrap_or("");
                            let pairing = item["connectionProperties"]["pairingState"]
                                .as_str()
                                .unwrap_or("");
                            let transport = item["connectionProperties"]["transportType"]
                                .as_str()
                                .unwrap_or("");
                            let is_connected = matches!(tunnel, "connected" | "available")
                                || (!transport.is_empty() && pairing == "paired");
                            let os_ver = item["deviceProperties"]["osVersionNumber"]
                                .as_str()
                                .unwrap_or("");
                            let platform_name = item["hardwareProperties"]["platform"]
                                .as_str()
                                .unwrap_or("iOS");
                            devices.push(SimulatorDevice {
                                id: id.to_owned(),
                                name: name.to_owned(),
                                platform: "ios_physical".into(),
                                state: if is_connected {
                                    "booted".into()
                                } else {
                                    "disconnected".into()
                                },
                                runtime: format!("{platform_name} {os_ver}").trim().to_owned(),
                                supports_touch: false,
                                supports_navigation: false,
                                supports_frame_preview: false,
                                serve_sim_installed: None,
                                transport_id: None,
                                host_device_id: None,
                            });
                        }
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_file(&tmp_path);
}

fn android_devices(text: &str) -> Vec<SimulatorDevice> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let id = fields.next()?;
            let state = match fields.next()? {
                "device" => "booted",
                pending @ ("unauthorized" | "offline") => pending,
                _ => return None,
            };
            let model = fields.find_map(|p| p.strip_prefix("model:")).unwrap_or(id);
            Some(SimulatorDevice {
                id: id.into(),
                name: model.replace('_', " "),
                platform: if id.starts_with("emulator-") {
                    "android_emulator"
                } else {
                    "android_physical"
                }
                .into(),
                state: state.into(),
                runtime: "android".into(),
                supports_touch: true,
                supports_navigation: controls::android_id(id) && state == "booted",
                supports_frame_preview: false,
                serve_sim_installed: None,
                transport_id: if controls::android_id(id) && state == "booted" {
                    line.split_whitespace().find_map(|field| {
                        field
                            .strip_prefix("transport_id:")?
                            .parse::<u32>()
                            .ok()
                            .filter(|id| *id > 0)
                    })
                } else {
                    None
                },
                host_device_id: None,
            })
        })
        .collect()
}

#[cfg(any(target_os = "macos", test))]
fn ios_simulators(bytes: &[u8], supports_touch: bool) -> Result<Vec<SimulatorDevice>, String> {
    let inventory: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|err| format!("Invalid simulator inventory: {err}"))?;
    let groups = inventory["devices"]
        .as_object()
        .ok_or("Xcode returned no simulator inventory.")?;
    let mut devices = Vec::new();
    for (runtime, rows) in groups {
        for item in rows.as_array().into_iter().flatten() {
            if item["isAvailable"].as_bool() == Some(false) {
                continue;
            }
            let (Some(id), Some(name), Some(state)) = (
                item["udid"].as_str(),
                item["name"].as_str(),
                item["state"].as_str(),
            ) else {
                continue;
            };
            devices.push(SimulatorDevice {
                id: id.into(),
                name: name.into(),
                platform: "ios_simulator".into(),
                state: state.to_ascii_lowercase(),
                runtime: runtime.clone(),
                supports_touch,
                supports_navigation: false,
                supports_frame_preview: state.eq_ignore_ascii_case("booted")
                    && controls::ios_id(id),
                serve_sim_installed: None,
                transport_id: None,
                host_device_id: None,
            });
        }
    }
    Ok(devices)
}

fn discovery_output(command: &mut Command, label: &str) -> Result<Vec<u8>, String> {
    let output = command.output().map_err(|err| format!("{label}: {err}"))?;
    if !output.status.success() {
        return Err(tool_failure(&output, label));
    }
    Ok(output.stdout)
}

#[tauri::command]
pub async fn devices_simulators_list() -> Result<Vec<SimulatorDevice>, String> {
    tokio::task::spawn_blocking(|| {
        let mut devices = Vec::new();
        let mut available = false;
        let mut errors = Vec::new();
        #[cfg(target_os = "macos")]
        {
            let has_serve_sim = controls::ios_available();
            match discovery_output(
                Command::new("xcrun").args(["simctl", "list", "devices", "--json"]),
                "Xcode simctl",
            )
            .and_then(|bytes| ios_simulators(&bytes, has_serve_sim || which::which("idb").is_ok()))
            {
                Ok(mut found) => {
                    for row in &mut found {
                        row.serve_sim_installed = Some(has_serve_sim);
                        row.supports_navigation =
                            has_serve_sim && row.state == "booted" && controls::ios_id(&row.id);
                    }
                    available = true;
                    devices.extend(found);
                }
                Err(error) => errors.push(error),
            }
            detect_physical_ios_devices(&mut devices);
        }
        let android = controls::local_tool("adb")
            .ok_or_else(|| "Android adb is unavailable.".to_owned())
            .and_then(|tool| {
                discovery_output(
                    Command::new(tool)
                        .env_remove("ADB_SERVER_SOCKET")
                        .env_remove("ANDROID_ADB_SERVER_ADDRESS")
                        .env_remove("ANDROID_ADB_SERVER_PORT")
                        .args(["devices", "-l"]),
                    "Android adb",
                )
            });
        match android {
            Ok(bytes) => {
                available = true;
                devices.extend(android_devices(&String::from_utf8_lossy(&bytes)));
            }
            Err(error) => errors.push(error),
        }
        // Preserve usable targets even on hosts with just one toolchain.
        if !available && devices.is_empty() {
            return Err(format!(
                "No local device tools responded. {}",
                errors.join(" ")
            ));
        }
        devices.sort_by(|a, b| {
            let a_booted = a.state == "booted";
            let b_booted = b.state == "booted";
            b_booted.cmp(&a_booted).then_with(|| a.name.cmp(&b.name))
        });

        Ok(devices)
    })
    .await
    .map_err(|err| err.to_string())?
}

fn capture_device_screenshot_bytes(platform: &str, device_id: &str) -> Result<Vec<u8>, String> {
    let file_name = format!("misty-sim-{}.png", uuid::Uuid::new_v4().simple());
    let out_path = std::env::temp_dir().join(file_name);
    let out_str = out_path.to_string_lossy().into_owned();

    if platform == "ios_simulator" {
        let output = Command::new("xcrun")
            .args(["simctl", "io", device_id, "screenshot", &out_str])
            .output()
            .map_err(|err| format!("Couldn't capture iOS screenshot: {err}"))?;
        if !output.status.success() {
            let _ = std::fs::remove_file(&out_path);
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if stderr.is_empty() {
                format!("Screenshot failed with {}", output.status)
            } else {
                stderr
            });
        }
        let bytes = std::fs::read(&out_path)
            .map_err(|err| format!("Couldn't read captured screenshot: {err}"));
        let _ = std::fs::remove_file(&out_path);
        bytes
    } else if platform == "ios_physical" {
        let output = Command::new("idevicescreenshot")
            .args(["-u", device_id, &out_str])
            .output()
            .map_err(|err| {
                format!(
                    "Physical iOS screenshot requires libimobiledevice (idevicescreenshot): {err}"
                )
            })?;
        if !output.status.success() {
            let _ = std::fs::remove_file(&out_path);
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if stderr.is_empty() {
                format!("Physical iOS screenshot failed with {}", output.status)
            } else {
                stderr
            });
        }
        let bytes = std::fs::read(&out_path)
            .map_err(|err| format!("Couldn't read captured screenshot: {err}"));
        let _ = std::fs::remove_file(&out_path);
        bytes
    } else {
        let output = Command::new("adb")
            .args(["-s", device_id, "exec-out", "screencap", "-p"])
            .output()
            .map_err(|err| format!("Couldn't capture Android screenshot: {err}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if stderr.is_empty() {
                format!("Screenshot failed with {}", output.status)
            } else {
                stderr
            });
        }
        Ok(output.stdout)
    }
}

fn parse_coords(value: Option<&str>, expected: usize) -> Result<Vec<i32>, String> {
    let raw = value.ok_or_else(|| "Missing coordinates.".to_owned())?;
    let nums: Result<Vec<i32>, _> = raw
        .split([',', ' '])
        .filter(|s| !s.is_empty())
        .map(|s| s.trim().parse::<i32>())
        .collect();
    let nums = nums.map_err(|_| "Coordinates must be integers like \"200,400\".".to_owned())?;
    if !(nums.len() == expected || (expected == 4 && nums.len() == 5))
        || nums.iter().any(|n| !(0..=65535).contains(n))
    {
        return Err(format!("Expected {expected} non-negative coordinates."));
    }
    Ok(nums)
}

fn tool_failure(output: &std::process::Output, label: &str) -> String {
    let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if detail.is_empty() {
        format!("{label} failed with {}", output.status)
    } else {
        detail
    }
}

fn checked_action_value(
    platform: &str,
    device: &str,
    action: &str,
    value: Option<String>,
) -> Result<Option<String>, String> {
    if !matches!(
        platform,
        "ios_simulator" | "ios_physical" | "android_emulator" | "android_physical"
    ) || device.is_empty()
        || device.len() > 255
        || device.starts_with('-')
        || !device
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:[]".contains(&b))
    {
        return Err("Choose a local device from the current list.".into());
    }
    if matches!(platform, "ios_physical" | "android_physical")
        && matches!(action, "boot" | "shutdown")
    {
        return Err("Power controls are available only for virtual devices.".into());
    }
    if action == "launch_app" {
        let id = value.as_deref().unwrap_or("");
        if id.len() > 255
            || !id.contains('.')
            || id.split('.').any(|part| {
                part.is_empty()
                    || part.starts_with('-')
                    || !part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            })
        {
            return Err("Enter an app identifier such as com.example.app.".into());
        }
    }
    if action == "open_url" {
        let raw = value.as_deref().unwrap_or("");
        let url = url::Url::parse(raw).map_err(|_| "Enter a complete HTTP or HTTPS URL.")?;
        if raw.len() > 4096
            || raw.chars().any(char::is_control)
            || !matches!(url.scheme(), "http" | "https")
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Use an HTTP or HTTPS URL without credentials.".into());
        }
        // adb shell joins arguments on the target. Pass the URL as a single
        // literal, including query separators. No local shell is involved.
        return Ok(Some(if platform.starts_with("android_") {
            format!("'{}'", url.as_str().replace('\'', "%27"))
        } else {
            url.to_string()
        }));
    }
    Ok(value)
}

#[tauri::command]
pub async fn devices_simulator_action(
    platform: String,
    device_id: String,
    action: String,
    value: Option<String>,
    transport_id: Option<u32>,
) -> Result<String, String> {
    let value = checked_action_value(&platform, &device_id, &action, value)?;
    if let Some(transport) = transport_id {
        if platform != "android_emulator" {
            return Err("Select a local Android emulator.".into());
        }
        if !matches!(action.as_str(), "home" | "rotate") {
            return stream::pinned_action(&device_id, transport, &action, value.as_deref()).await;
        }
    }
    if matches!(action.as_str(), "home" | "rotate") {
        return controls::run(
            &platform,
            &device_id,
            &action,
            value.as_deref(),
            transport_id,
        )
        .await;
    }
    #[cfg(target_os = "macos")]
    if platform == "ios_simulator"
        && matches!(action.as_str(), "tap" | "swipe")
        && serve_sim::is_available()
    {
        if action == "tap" {
            let coords = parse_coords(value.as_deref(), 2)?;
            return serve_sim::tap(&device_id, coords[0], coords[1]).await;
        }
        let coords = parse_coords(value.as_deref(), 4)?;
        let dur = coords.get(4).copied().unwrap_or(250).clamp(50, 5000);
        return serve_sim::swipe(
            &device_id,
            coords[0],
            coords[1],
            coords[2],
            coords[3],
            dur,
        )
        .await;
    }
    tokio::task::spawn_blocking(move || {
        if action == "screenshot" {
            let bytes = capture_device_screenshot_bytes(&platform, &device_id)?;
            let file_name = format!("misty-sim-{}.png", uuid::Uuid::new_v4().simple());
            let out_path = std::env::temp_dir().join(file_name);
            std::fs::write(&out_path, &bytes)
                .map_err(|err| format!("Couldn't save screenshot: {err}"))?;
            return Ok(out_path.to_string_lossy().into_owned());
        }

        if action == "live_screenshot" {
            let bytes = capture_device_screenshot_bytes(&platform, &device_id)?;
            let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
            return Ok(format!("data:image/png;base64,{encoded}"));
        }

        if action == "tap" {
            let coords = parse_coords(value.as_deref(), 2)?;
            let (x, y) = (coords[0], coords[1]);
            if platform == "ios_simulator" {
                if let Ok(idb) = which::which("idb") {
                    let output = Command::new(idb)
                        .args([
                            "ui",
                            "tap",
                            "--udid",
                            &device_id,
                            &x.to_string(),
                            &y.to_string(),
                        ])
                        .output()
                        .map_err(|err| err.to_string())?;
                    if output.status.success() {
                        return Ok(format!("Tapped ({x}, {y})"));
                    }
                    return Err(tool_failure(&output, "Simulator tap"));
                }
                return Err("Install serve-sim (or idb) for iOS Simulator gestures.".into());
            }
            if platform == "ios_physical" {
                return Err(
                    "Direct coordinate tap on physical iOS devices requires WDA/idb companion."
                        .into(),
                );
            }
            let output = Command::new("adb")
                .args([
                    "-s",
                    &device_id,
                    "shell",
                    "input",
                    "tap",
                    &x.to_string(),
                    &y.to_string(),
                ])
                .output()
                .map_err(|err| format!("Couldn't run adb tap: {err}"))?;
            if !output.status.success() {
                return Err(tool_failure(&output, "Android gesture"));
            }
            return Ok(format!("Tapped ({x}, {y})"));
        }

        if action == "swipe" {
            let coords = parse_coords(value.as_deref(), 4)?;
            let (x1, y1, x2, y2) = (coords[0], coords[1], coords[2], coords[3]);
            let dur = coords.get(4).copied().unwrap_or(250).clamp(50, 5000);
            if platform == "ios_simulator" {
                if let Ok(idb) = which::which("idb") {
                    let output = Command::new(idb)
                        .args([
                            "ui",
                            "swipe",
                            "--udid",
                            &device_id,
                            &x1.to_string(),
                            &y1.to_string(),
                            &x2.to_string(),
                            &y2.to_string(),
                        ])
                        .output()
                        .map_err(|err| err.to_string())?;
                    if output.status.success() {
                        return Ok(format!("Swiped ({x1},{y1}) -> ({x2},{y2})"));
                    }
                    return Err(tool_failure(&output, "Simulator swipe"));
                }
                return Err("Install serve-sim (or idb) for iOS Simulator gestures.".into());
            }
            if platform == "ios_physical" {
                return Err(
                    "Direct swipe on physical iOS devices requires WDA/idb companion.".into(),
                );
            }
            let output = Command::new("adb")
                .args([
                    "-s",
                    &device_id,
                    "shell",
                    "input",
                    "swipe",
                    &x1.to_string(),
                    &y1.to_string(),
                    &x2.to_string(),
                    &y2.to_string(),
                    &dur.to_string(),
                ])
                .output()
                .map_err(|err| format!("Couldn't run adb swipe: {err}"))?;
            if !output.status.success() {
                return Err(tool_failure(&output, "Android gesture"));
            }
            return Ok(format!("Swiped ({x1},{y1}) -> ({x2},{y2})"));
        }

        let output = if platform == "ios_simulator" {
            match action.as_str() {
                "boot" => Command::new("xcrun")
                    .args(["simctl", "boot", &device_id])
                    .output(),
                "shutdown" => Command::new("xcrun")
                    .args(["simctl", "shutdown", &device_id])
                    .output(),
                "open_url" => {
                    let url = value.ok_or("Missing URL.")?;
                    Command::new("xcrun")
                        .args(["simctl", "openurl", &device_id, &url])
                        .output()
                }
                "launch_app" => {
                    let bundle = value.ok_or("Missing bundle identifier.")?;
                    Command::new("xcrun")
                        .args(["simctl", "launch", &device_id, &bundle])
                        .output()
                }
                _ => return Err(format!("Unsupported iOS simulator action: {action}")),
            }
        } else if platform == "ios_physical" {
            match action.as_str() {
                "launch_app" => {
                    let bundle = value.ok_or("Missing bundle identifier.")?;
                    Command::new("xcrun")
                        .args([
                            "devicectl",
                            "device",
                            "process",
                            "launch",
                            "--device",
                            &device_id,
                            &bundle,
                        ])
                        .output()
                }
                "open_url" => {
                    let url = value.ok_or("Missing URL.")?;
                    Command::new("xcrun")
                        .args([
                            "devicectl",
                            "device",
                            "process",
                            "launch",
                            "--device",
                            &device_id,
                            "com.apple.mobilesafari",
                            &url,
                        ])
                        .output()
                }
                _ => return Err(format!("Unsupported physical iOS device action: {action}")),
            }
        } else {
            match action.as_str() {
                "boot" => Command::new("adb")
                    .args(["-s", &device_id, "wait-for-device"])
                    .output(),
                "shutdown" => Command::new("adb")
                    .args(["-s", &device_id, "emu", "kill"])
                    .output(),
                "open_url" => {
                    let url = value.ok_or("Missing URL.")?;
                    Command::new("adb")
                        .args([
                            "-s",
                            &device_id,
                            "shell",
                            "am",
                            "start",
                            "-a",
                            "android.intent.action.VIEW",
                            "-d",
                            &url,
                        ])
                        .output()
                }
                "launch_app" => {
                    let pkg = value.ok_or("Missing package name.")?;
                    Command::new("adb")
                        .args(["-s", &device_id, "shell", "monkey", "-p", &pkg, "1"])
                        .output()
                }
                _ => return Err(format!("Unsupported Android device action: {action}")),
            }
        }
        .map_err(|err| format!("Couldn't run device tool: {err}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if stderr.is_empty() {
                format!("Device command exited with {}", output.status)
            } else {
                stderr
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[allow(dead_code)]
pub async fn devices_remote_simulator_relay(
    request: RemoteDeviceRelayRequest,
) -> Result<RemoteDeviceRelayResponse, String> {
    if request.host_device_id.trim().is_empty() {
        return Err("Missing remote host device ID.".into());
    }
    Err("Remote simulator relay is not available yet.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulator_inventory_keeps_transitions_without_inventing_devices() {
        let bytes=br#"{"devices":{"iOS-18-2":[{"udid":"one","name":"Phone","state":"Booting"},{"udid":"two","name":"Tablet","state":"Shutdown"},{"udid":"old","name":"Missing","state":"Shutdown","isAvailable":false}]}}"#;
        let targets = ios_simulators(bytes, false).unwrap();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].state, "booting");
        assert_eq!(targets[1].state, "shutdown");
        assert!(!targets[1].supports_touch);
        assert!(ios_simulators(b"{}", true).is_err());
    }

    #[test]
    fn discovery_keeps_unavailable_devices_visible() {
        let results=android_devices("List of devices attached\nemulator-5554 device model:Pixel_8\nphone1 unauthorized\nphone2 offline\n");
        assert_eq!(results.len(), 3);
        assert_eq!(results[0].platform, "android_emulator");
        assert_eq!(results[0].name, "Pixel 8");
        assert_eq!(results[1].state, "unauthorized");
        assert_eq!(results[2].state, "offline");
        assert_eq!(
            serde_json::to_value(&results[0]).unwrap()["supportsTouch"],
            true
        );
    }
    #[test]
    fn rejects_unknown_targets_bad_values_and_physical_power() {
        let cmd = |platform: &str, id: &str, action: &str, value: &str| {
            checked_action_value(platform, id, action, Some(value.into()))
        };
        assert!(cmd("other", "phone", "tap", "1,2").is_err());
        assert!(cmd("ios_simulator", "--help", "boot", "").is_err());
        assert!(cmd("android_physical", "phone", "shutdown", "").is_err());
        assert!(cmd("android_physical", "phone", "open_url", "file:///tmp/a").is_err());
        assert!(cmd(
            "android_physical",
            "phone",
            "open_url",
            "https://user:password@example.com"
        )
        .is_err());
        assert!(cmd(
            "android_emulator",
            "emulator-5554",
            "launch_app",
            "com.bad package"
        )
        .is_err());
        assert!(cmd(
            "ios_simulator",
            "sim",
            "launch_app",
            "com.example.Test-runner"
        )
        .is_ok());
        assert_eq!(
            cmd(
                "android_emulator",
                "emulator-5554",
                "open_url",
                "https://example.net/path?a=1&b=2"
            )
            .unwrap()
            .unwrap(),
            "'https://example.net/path?a=1&b=2'"
        );
        assert_eq!(
            cmd(
                "ios_simulator",
                "sim",
                "open_url",
                "https://example.net/path"
            )
            .unwrap()
            .unwrap(),
            "https://example.net/path"
        );
    }
    #[test]
    fn accepts_single_taps_or_complete_swipes() {
        assert_eq!(parse_coords(Some("5,10"), 2).unwrap(), [5, 10]);
        assert_eq!(
            parse_coords(Some("5,10,1,2,250"), 4).unwrap(),
            [5, 10, 1, 2, 250]
        );
        assert!(parse_coords(Some("10,-2"), 2).is_err());
        assert!(parse_coords(Some("5,10,1"), 2).is_err());
        assert!(parse_coords(Some("5,10"), 4).is_err());
    }
}
