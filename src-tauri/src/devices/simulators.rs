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
}

#[tauri::command]
pub async fn devices_simulators_list() -> Result<Vec<SimulatorDevice>, String> {
    tokio::task::spawn_blocking(|| {
        let mut devices = Vec::new();

        #[cfg(target_os = "macos")]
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
                                    if state != "Booted" {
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
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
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
                        });
                    }
                }
            }
        }

        Ok(devices)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn devices_simulator_action(
    platform: String,
    device_id: String,
    action: String,
    value: Option<String>,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let output = if platform == "ios_simulator" {
            match action.as_str() {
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
        } else {
            match action.as_str() {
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
