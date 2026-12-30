//! What the programs an agent runs in get from their surroundings, in the app and in its background program alike.

use std::ffi::OsString;
use std::path::PathBuf;
#[cfg(not(windows))]
use std::time::{Duration, Instant};

fn is_blocked_inherited_env(key: &str) -> bool {
    if matches!(key, "CARGO_HOME" | "RUSTUP_HOME") {
        return false;
    }
    matches!(
        key,
        "CLAUDECODE"
            | "CLAUDE_PID"
            | "CLAUDE_EFFORT"
            | "AI_AGENT"
            | "CARGO"
            | "RUSTC"
            | "RUSTDOC"
            | "OUT_DIR"
            | "BAGGAGE"
    ) || key.starts_with("CLAUDE_CODE_")
        || key.starts_with("CLAUDE_PREVIEW_")
        || key.starts_with("CARGO_")
        || key.starts_with("RUSTC_")
        || key.starts_with("TAURI_")
        || key.starts_with("MISTY_DESKTOP_DEV_")
        || key.starts_with("MISTY_DEV_")
        || key.starts_with("SENTRY_")
}

/// What a variable of Misty's own surroundings holds, trimmed, unless that is nothing.
pub fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn text(value: &OsString) -> Option<String> {
    value.to_str().map(str::to_owned)
}

/// What a run gets from its surroundings: everything Misty itself has, except what is only for Misty.
pub fn run_env(own: &[(OsString, OsString)], path: OsString) -> Vec<(String, String)> {
    build_run_env(std::env::vars_os(), own, path)
}

pub fn build_run_env(
    inherited: impl IntoIterator<Item = (OsString, OsString)>,
    own: &[(OsString, OsString)],
    path: OsString,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = inherited
        .into_iter()
        .filter_map(|(key, value)| {
            let key = key.into_string().ok()?;
            if is_blocked_inherited_env(&key) {
                return None;
            }
            Some((key, value.into_string().ok()?))
        })
        .collect();
    let mut set = |key: String, value: String| {
        env.retain(|(have, _)| have != &key);
        env.push((key, value));
    };
    for (key, value) in own {
        if let (Some(key), Some(value)) = (text(key), text(value)) {
            set(key, value);
        }
    }
    if let Some(path) = text(&path) {
        set("PATH".into(), path);
    }
    env
}

/// The surroundings for a run nobody gave any, such as one another device starts.
pub fn usual_run_env() -> Vec<(String, String)> {
    run_env(&[], usual_path())
}

/// Misty's own `PATH`, then the folders programs are usually installed in.
#[allow(
    clippy::disallowed_methods,
    reason = "looks for the folders installed programs live in, which lie outside the gate"
)]
pub fn usual_path() -> OsString {
    let own = std::env::var_os("PATH").unwrap_or_default();
    let mut folders: Vec<PathBuf> = Vec::new();
    #[cfg(not(windows))]
    let more = installed_program_folders();
    #[cfg(windows)]
    let more: Vec<PathBuf> = Vec::new();
    for folder in std::env::split_paths(&own).chain(more.into_iter().filter(|it| it.is_dir())) {
        if folder.is_absolute() && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    std::env::join_paths(folders).unwrap_or(own)
}

/// Where agent CLIs and the tools they need are usually installed, and what a login shell adds. A program started at
/// login has almost none of these in its own `PATH`.
#[cfg(not(windows))]
#[allow(
    clippy::disallowed_methods,
    reason = "looks for the folders installed programs live in, which lie outside the gate"
)]
pub fn installed_program_folders() -> Vec<PathBuf> {
    let mut paths = vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/bin"),
    ];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        paths.push(home.join(".local/bin"));
        paths.push(home.join(".codex-cli/bin"));
        paths.push(home.join(".local/share/mise/shims"));
        paths.push(home.join(".cargo/bin"));
        paths.push(home.join(".bun/bin"));
        paths.push(home.join(".volta/bin"));
        paths.push(home.join(".claude/local"));
        paths.push(home.join(".npm-global/bin"));
        let nvm_root = home.join(".nvm/versions/node");
        if let Ok(entries) = std::fs::read_dir(nvm_root) {
            for entry in entries.flatten() {
                let bin_path = entry.path().join("bin");
                if bin_path.is_dir() {
                    paths.push(bin_path);
                }
            }
        }
    }
    // The login shell comes first, so a run uses the same copy of a program as the person's terminal.
    let mut found: Vec<PathBuf> = Vec::new();
    for folder in login_shell_path()
        .map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .chain(paths)
    {
        if !found.contains(&folder) {
            found.push(folder);
        }
    }
    found
}

#[cfg(not(windows))]
fn login_shell_path() -> Option<String> {
    static ASKED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ASKED.get_or_init(ask_login_shell_path).clone()
}

#[cfg(not(windows))]
fn ask_login_shell_path() -> Option<String> {
    const MARK: &str = "__MISTY_PATH__";
    let shell = std::env::var("SHELL").unwrap_or_else(|_| {
        let shell = if cfg!(target_os = "macos") {
            "/bin/zsh"
        } else {
            "/bin/bash"
        };
        shell.into()
    });
    let mut output = (!cfg!(test)).then(tempfile::tempfile)?.ok()?;
    let mut child = std::process::Command::new(shell)
        .args(["-l", "-i", "-c", &format!("echo '{MARK}'\"$PATH\"")])
        .stdin(std::process::Stdio::null())
        .stdout(output.try_clone().ok()?)
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() > Duration::from_secs(3) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(_) => return None,
        }
    }
    std::io::Seek::rewind(&mut output).ok()?;
    let text = std::io::read_to_string(std::io::Read::take(output, 1 << 20)).ok()?;
    let path = text.rsplit(MARK).next()?.lines().next()?.trim().to_string();
    (!path.is_empty()).then_some(path)
}

/// PowerShell 7 when it's installed, the PowerShell in Windows, or Command Prompt.
#[cfg(windows)]
#[allow(
    clippy::disallowed_methods,
    reason = "checks which of Windows' own shells are installed"
)]
pub fn windows_shell() -> PathBuf {
    [
        ("ProgramFiles", r"PowerShell\7\pwsh.exe"),
        (
            "SystemRoot",
            r"System32\WindowsPowerShell\v1.0\powershell.exe",
        ),
    ]
    .into_iter()
    .filter_map(|(root, program)| Some(PathBuf::from(std::env::var_os(root)?).join(program)))
    .find(|shell| shell.is_file())
    .or_else(|| std::env::var_os("COMSPEC").map(PathBuf::from))
    .unwrap_or_else(|| "cmd.exe".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherited_env_filter_strips_nested_session_and_dev_vars() {
        for blocked in [
            "CLAUDECODE",
            "CLAUDE_CODE_ENTRYPOINT",
            "CLAUDE_PID",
            "CARGO_MANIFEST_DIR",
            "TAURI_ENV_DEBUG",
            "MISTY_DEV_MODE",
            "SENTRY_DSN",
        ] {
            assert!(
                is_blocked_inherited_env(blocked),
                "expected {blocked} to be blocked"
            );
        }
        for allowed in [
            "CARGO_HOME",
            "RUSTUP_HOME",
            "CLAUDE_CONFIG_DIR",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ANTHROPIC_API_KEY",
        ] {
            assert!(
                !is_blocked_inherited_env(allowed),
                "expected {allowed} to be allowed"
            );
        }
    }
}
