//! Login-shell environment probing shared by the GUI engines. Only valid variables named by
//! the config are queried, and values never reach the log. Names are passed as separate
//! positional arguments, never spliced into shell code; a probe dropped on timeout is killed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

pub const FRAME_START_PREFIX: &str = "__MISTY_ENV_START__";

pub const FRAME_END_PREFIX: &str = "__MISTY_ENV_END__";

pub const RESOLUTION_TIMEOUT: Duration = Duration::from_secs(5);

pub const SHELL_SCRIPT: &str = r#"
for key in "$@"; do
  printf '%s%s\n' "__MISTY_ENV_START__" "$key"
  value=$(/usr/bin/printenv -- "$key" 2>/dev/null || true)
  printf '%s\n' "$value"
  printf '%s%s\n' "__MISTY_ENV_END__" "$key"
done
"#;

pub struct Probe {
    pub program: PathBuf,
    pub login: bool,
    pub extra_env: Vec<(String, String)>,
}

pub fn login_probe() -> Option<Probe> {
    allowed_shell().map(|program| Probe {
        program,
        login: true,
        extra_env: Vec::new(),
    })
}

#[allow(
    clippy::disallowed_methods,
    reason = "looks for the system's login shell, which lives outside the gate"
)]
pub fn allowed_shell() -> Option<PathBuf> {
    if let Some(shell) = std::env::var_os("SHELL") {
        return allowlisted_shell(Path::new(&shell)).map(Path::to_path_buf);
    }
    let default = if cfg!(target_os = "macos") {
        Path::new("/bin/zsh")
    } else {
        Path::new("/bin/bash")
    };
    default.exists().then(|| default.to_path_buf())
}

pub fn allowlisted_shell(path: &Path) -> Option<&Path> {
    let name = path.file_name()?.to_str()?;
    ((name == "zsh" || name == "bash") && path.is_absolute()).then_some(path)
}

pub fn is_valid_env_name(value: &str) -> bool {
    !value.is_empty()
        && value.chars().enumerate().all(|(index, ch)| {
            (index == 0 && (ch == '_' || ch.is_ascii_alphabetic()))
                || (index > 0 && (ch == '_' || ch.is_ascii_alphanumeric()))
        })
}

pub fn env_name_eq(name: &std::ffi::OsStr, key: &str) -> bool {
    if cfg!(windows) {
        name.to_string_lossy().eq_ignore_ascii_case(key)
    } else {
        name == key
    }
}

pub fn env_has_non_empty_value(command: &Command, key: &str) -> bool {
    command
        .as_std()
        .get_envs()
        .any(|(name, _)| env_name_eq(name, key))
        || std::env::var_os(key).is_some_and(|value| !value.is_empty())
}

pub async fn resolve_from_shell(
    probe: &Probe,
    keys: &[String],
) -> Option<BTreeMap<String, String>> {
    if keys.iter().any(|key| !is_valid_env_name(key)) {
        return None;
    }
    if keys.is_empty() {
        return Some(BTreeMap::new());
    }
    let mut command = Command::new(&probe.program);
    if probe.login {
        command.arg("-l").arg("-i");
    }
    command
        .arg("-c")
        .arg(SHELL_SCRIPT)
        .arg("misty-env")
        .args(keys)
        .envs(probe.extra_env.iter().cloned())
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let output = timeout(RESOLUTION_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(parse_framed_values(&output.stdout, keys))
}

pub fn parse_framed_values(stdout: &[u8], keys: &[String]) -> BTreeMap<String, String> {
    let text = String::from_utf8_lossy(stdout);
    let mut values = BTreeMap::new();
    for key in keys {
        let start_marker = format!("{FRAME_START_PREFIX}{key}\n");
        let end_marker = format!("{FRAME_END_PREFIX}{key}\n");
        let Some(start) = text.find(&start_marker) else {
            continue;
        };
        let value_start = start + start_marker.len();
        let Some(end) = text[value_start..].find(&end_marker) else {
            continue;
        };
        let value = text[value_start..value_start + end].trim();
        if !value.is_empty() {
            values.insert(key.clone(), value.to_string());
        }
    }
    values
}

#[cfg(test)]
#[path = "shell_env_tests.rs"]
mod tests;
