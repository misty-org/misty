use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MistyJsonScripts {
    pub setup: Option<String>,
    pub dev: Option<String>,
    pub settle: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MistyJsonWorktree {
    pub directory: Option<String>,
    pub branch_prefix: Option<String>,
    #[serde(default)]
    pub copy_files: Vec<String>,
    #[serde(default)]
    pub symlink_files: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MistyJsonCleanup {
    pub max_worktree_age_days: Option<u32>,
    #[serde(default)]
    pub auto_prune_merged: bool,
    #[serde(default)]
    pub remove_on_settle: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MistyJsonConfig {
    #[serde(default)]
    pub scripts: MistyJsonScripts,
    #[serde(default)]
    pub worktree: MistyJsonWorktree,
    #[serde(default)]
    pub cleanup: MistyJsonCleanup,
    #[serde(default)]
    pub keep_default_branch_current: bool,
}

fn read_config(folder: &str) -> Result<Option<MistyJsonConfig>, String> {
    let file = Path::new(folder).join("misty.json");
    if !file.is_file() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&file)
        .map_err(|err| format!("Couldn't read misty.json: {err}"))?;
    let cfg: MistyJsonConfig =
        serde_json::from_str(&raw).map_err(|err| format!("Invalid misty.json: {err}"))?;
    if let Some(ref dir) = cfg.worktree.directory {
        if dir.contains("..") {
            return Err("misty.json worktree.directory must not contain '..'.".into());
        }
    }
    Ok(Some(cfg))
}

#[tauri::command]
pub async fn project_misty_json_read(folder: String) -> Result<Option<MistyJsonConfig>, String> {
    tokio::task::spawn_blocking(move || read_config(&folder))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn project_misty_json_run(folder: String, script: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cfg = read_config(&folder)?
            .ok_or_else(|| "No misty.json found in that folder.".to_owned())?;
        let command = match script.as_str() {
            "setup" => cfg.scripts.setup,
            "dev" => cfg.scripts.dev,
            "settle" => cfg.scripts.settle,
            _ => return Err(format!("Unknown misty.json script: {script}")),
        }
        .ok_or_else(|| format!("misty.json has no `{script}` script."))?;

        #[cfg(windows)]
        let output = Command::new("cmd")
            .args(["/C", &command])
            .current_dir(&folder)
            .output();
        #[cfg(not(windows))]
        let output = Command::new("sh")
            .args(["-c", &command])
            .current_dir(&folder)
            .output();

        let output = output.map_err(|err| format!("Couldn't run `{script}`: {err}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if stderr.is_empty() {
                format!("`{script}` exited with {}", output.status)
            } else {
                stderr
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    })
    .await
    .map_err(|err| err.to_string())?
}
