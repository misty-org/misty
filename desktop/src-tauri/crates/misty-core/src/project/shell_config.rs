//! Configurable local terminal shell program, startup flags, WSL distro, and host env vars.
//! Stored only on this computer under `~/.misty/shell_config.json` (never synced).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShellConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl_distro: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DetectedShell {
    pub id: String,
    pub label: String,
    pub program: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl_distro: Option<String>,
}

fn shell_config_path() -> Option<PathBuf> {
    crate::files::paths::misty_home_dir().map(|home| home.join("shell_config.json"))
}

pub fn read_shell_config() -> ShellConfig {
    shell_config_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|raw| serde_json::from_str::<ShellConfig>(&raw).ok())
        .unwrap_or_default()
}

pub fn write_shell_config(mut config: ShellConfig) -> Result<ShellConfig, String> {
    config.program = config
        .program
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(ref prog) = config.program {
        if prog.contains('\0') {
            return Err("Shell path contains an invalid character.".into());
        }
        let path = Path::new(prog);
        if path.is_absolute() && !path.is_file() {
            return Err(format!("Shell program `{prog}` was not found on disk."));
        }
    }
    config.args = config
        .args
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && !s.contains('\0'))
        .take(32)
        .collect();
    config.wsl_distro = config
        .wsl_distro
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains('\0'))
        .map(str::to_owned);
    let mut clean_env = BTreeMap::new();
    for (k, v) in config.env {
        let key = k.trim();
        if key.is_empty()
            || key.len() > 128
            || key.contains('=')
            || key.contains('\0')
            || v.contains('\0')
        {
            continue;
        }
        clean_env.insert(key.to_owned(), v);
    }
    config.env = clean_env;

    if let Some(path) = shell_config_path() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Couldn't prepare Misty config directory: {e}"))?;
        }
        let bytes = serde_json::to_vec_pretty(&config)
            .map_err(|e| format!("Couldn't serialize shell configuration: {e}"))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &bytes)
            .map_err(|e| format!("Couldn't write shell configuration: {e}"))?;
        std::fs::rename(&tmp, &path)
            .map_err(|e| format!("Couldn't save shell configuration: {e}"))?;
    }
    Ok(config)
}

pub fn detect_available_shells() -> Vec<DetectedShell> {
    let mut out = Vec::new();
    #[cfg(not(windows))]
    {
        let candidates: &[(&str, &str, &[&str])] = &[
            (
                "zsh",
                "Zsh",
                &["/bin/zsh", "/opt/homebrew/bin/zsh", "/usr/bin/zsh"],
            ),
            (
                "bash",
                "Bash",
                &["/opt/homebrew/bin/bash", "/bin/bash", "/usr/bin/bash"],
            ),
            (
                "fish",
                "Fish",
                &[
                    "/opt/homebrew/bin/fish",
                    "/usr/local/bin/fish",
                    "/usr/bin/fish",
                ],
            ),
            (
                "pwsh",
                "PowerShell",
                &[
                    "/opt/homebrew/bin/pwsh",
                    "/usr/local/bin/pwsh",
                    "/usr/bin/pwsh",
                ],
            ),
            (
                "nu",
                "Nushell",
                &["/opt/homebrew/bin/nu", "/usr/local/bin/nu", "/usr/bin/nu"],
            ),
            ("sh", "POSIX sh", &["/bin/sh"]),
        ];
        for (id, label, paths) in candidates {
            if let Some(found) = paths.iter().find(|p| Path::new(p).is_file()) {
                out.push(DetectedShell {
                    id: (*id).to_owned(),
                    label: (*label).to_owned(),
                    program: (*found).to_owned(),
                    wsl_distro: None,
                });
            }
        }
    }
    #[cfg(windows)]
    {
        for (id, label, prog) in [
            ("pwsh", "PowerShell 7", "pwsh.exe"),
            ("powershell", "Windows PowerShell", "powershell.exe"),
            ("cmd", "Command Prompt", "cmd.exe"),
            ("git-bash", "Git Bash", r"C:\Program Files\Git\bin\bash.exe"),
        ] {
            let exists = if Path::new(prog).is_absolute() {
                Path::new(prog).is_file()
            } else {
                Command::new("where")
                    .arg(prog)
                    .output()
                    .is_ok_and(|o| o.status.success())
            };
            if exists {
                out.push(DetectedShell {
                    id: id.to_owned(),
                    label: label.to_owned(),
                    program: prog.to_owned(),
                    wsl_distro: None,
                });
            }
        }
        if let Ok(output) = Command::new("wsl.exe").args(["--list", "--quiet"]).output() {
            if output.status.success() {
                let raw = String::from_utf8_lossy(&output.stdout).replace('\0', "");
                for line in raw.lines() {
                    let distro = line.trim();
                    if !distro.is_empty() {
                        out.push(DetectedShell {
                            id: format!("wsl:{distro}"),
                            label: format!("WSL ({distro})"),
                            program: "wsl.exe".to_owned(),
                            wsl_distro: Some(distro.to_owned()),
                        });
                    }
                }
            }
        }
    }
    out
}
