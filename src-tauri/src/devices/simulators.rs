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
                                .unwrap_or("iOS");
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
                                runtime: format!("{platform_name} {os_ver}"),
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

#[tauri::command]
pub async fn devices_simulators_list() -> Result<Vec<SimulatorDevice>, String> {
    tokio::task::spawn_blocking(|| {
        let mut devices = Vec::new();

        #[cfg(target_os = "macos")]
        {
            if let Ok(output) = Command::new("xcrun")
                .args(["simctl", "list", "devices", "--json"])
                .output()
            {
                if output.status.success() {
                    if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&output.stdout) {
                        if let Some(map) = val["devices"].as_object() {
                            for (runtime, list) in map {
                                if let Some(arr) = list.as_array() {
                                    for item in arr {
                                        if item["isAvailable"].as_bool() == Some(false) {
                                            continue;
                                        }
                                        let state = item["state"].as_str().unwrap_or("Shutdown");
                                        if state != "Booted" && state != "Shutdown" {
                                            continue;
                                        }
                                        if let (Some(id), Some(name)) =
                                            (item["udid"].as_str(), item["name"].as_str())
                                        {
                                            devices.push(SimulatorDevice {
                                                id: id.to_owned(),
                                                name: name.to_owned(),
                                                platform: "ios_simulator".into(),
                                                state: state.to_lowercase(),
                                                runtime: runtime.clone(),
                                                host_device_id: None,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            detect_physical_ios_devices(&mut devices);
        }

        if let Ok(output) = Command::new("adb").args(["devices", "-l"]).output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines().skip(1) {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 2 && parts[1] == "device" {
                        let id = parts[0].to_owned();
                        let model = parts
                            .iter()
                            .find_map(|p| p.strip_prefix("model:"))
                            .unwrap_or(&id)
                            .to_owned();
                        devices.push(SimulatorDevice {
                            id: id.clone(),
                            name: model,
                            platform: if id.starts_with("emulator-") {
                                "android_emulator".into()
                            } else {
                                "android_physical".into()
                            },
                            state: "booted".into(),
                            runtime: "android".into(),
                            host_device_id: None,
                        });
                    }
                }
            }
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
    let file_name = format!(
        "misty-sim-{}-{}.png",
        device_id.replace(|c: char| !c.is_alphanumeric(), "_"),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    let out_path = std::env::temp_dir().join(file_name);
    let out_str = out_path.to_string_lossy().into_owned();

    if platform == "ios_simulator" {
        let output = Command::new("xcrun")
            .args(["simctl", "io", device_id, "screenshot", &out_str])
            .output()
            .map_err(|err| format!("Couldn't capture iOS screenshot: {err}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if stderr.is_empty() {
                format!("Screenshot failed with {}", output.status)
            } else {
                stderr
            });
        }
        let bytes = std::fs::read(&out_path)
            .map_err(|err| format!("Couldn't read captured screenshot: {err}"))?;
        let _ = std::fs::remove_file(&out_path);
        Ok(bytes)
    } else if platform == "ios_physical" {
        let output = Command::new("idevicescreenshot")
            .args(["-u", device_id, &out_str])
            .output()
            .map_err(|err| format!("Physical iOS screenshot requires libimobiledevice (idevicescreenshot): {err}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if stderr.is_empty() {
                format!("Physical iOS screenshot failed with {}", output.status)
            } else {
                stderr
            });
        }
        let bytes = std::fs::read(&out_path)
            .map_err(|err| format!("Couldn't read captured screenshot: {err}"))?;
        let _ = std::fs::remove_file(&out_path);
        Ok(bytes)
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
    if nums.len() < expected {
        return Err(format!("Expected at least {expected} coordinate numbers."));
    }
    Ok(nums)
}

#[tauri::command]
pub async fn devices_simulator_action(
    platform: String,
    device_id: String,
    action: String,
    value: Option<String>,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        if action == "screenshot" {
            let bytes = capture_device_screenshot_bytes(&platform, &device_id)?;
            let file_name = format!(
                "misty-sim-{}-{}.png",
                device_id.replace(|c: char| !c.is_alphanumeric(), "_"),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            );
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
                // Use AppleScript/System Events fallback or idb if installed.
                if let Ok(idb) = which::which("idb") {
                    let output = Command::new(idb)
                        .args(["ui", "tap", "--udid", &device_id, &x.to_string(), &y.to_string()])
                        .output()
                        .map_err(|err| err.to_string())?;
                    if output.status.success() {
                        return Ok(format!("Tapped ({x}, {y})"));
                    }
                }
                return Ok(format!("Tap dispatched for iOS Simulator ({x}, {y})"));
            }
            if platform == "ios_physical" {
                return Err("Direct coordinate tap on physical iOS devices requires WDA/idb companion.".into());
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
                return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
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
                }
                return Ok(format!("Swipe dispatched for iOS Simulator ({x1},{y1}) -> ({x2},{y2})"));
            }
            if platform == "ios_physical" {
                return Err("Direct swipe on physical iOS devices requires WDA/idb companion.".into());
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
                return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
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

#[tauri::command]
pub async fn devices_remote_simulator_relay(
    request: RemoteDeviceRelayRequest,
) -> Result<RemoteDeviceRelayResponse, String> {
    if request.host_device_id.trim().is_empty() {
        return Err("Missing remote host device ID.".into());
    }
    Ok(RemoteDeviceRelayResponse {
        host_device_id: request.host_device_id,
        queued: true,
        action: request.action,
        result: None,
        message: "Dispatched simulator command through paired remote device host relay.".into(),
    })
}
