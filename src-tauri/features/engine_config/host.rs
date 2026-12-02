use std::ffi::OsString;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::OnceLock;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use crate::engine_support::settings::AppSettings;

pub type Pending<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BundleFile {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

pub enum AppServerError {
    NotInstalled,
    Refused { message: String },
    Failed(String),
}

pub struct Host {
    pub version: &'static str,
    pub is_person_window: fn(&str) -> bool,
    pub read_picked: fn(&Path) -> Result<Vec<u8>, String>,
    pub find_program: fn(&str) -> Option<PathBuf>,
    pub search_path: fn() -> OsString,
    pub command_for: fn(&Path) -> tokio::process::Command,
    pub engine_bin: fn(&AppSettings, &str) -> String,
    pub installed: fn(&str) -> bool,
    pub engine_busy: fn(&str) -> bool,
    pub codex_home: fn() -> PathBuf,
    pub codex_plugin_skills_dirs: fn(&Path) -> Vec<(PathBuf, &'static str)>,
    pub unpack_bundle: fn(BundleFile) -> Pending<Result<PathBuf, String>>,
    pub codex_app_server_call: fn(
        tokio::process::Command,
        &'static str,
        Duration,
    ) -> Pending<Result<Value, AppServerError>>,
}

static HOST: OnceLock<Host> = OnceLock::new();

pub fn set(host: Host) {
    let _ = HOST.set(host);
}

#[cfg(not(test))]
pub(crate) fn host() -> &'static Host {
    HOST.get()
        .expect("the app hands engine settings their host at startup")
}

#[cfg(test)]
pub(crate) fn host() -> &'static Host {
    HOST.get().unwrap_or(&tests::BARE)
}

pub(crate) fn engine_busy(engine: &str) -> bool {
    (host().engine_busy)(engine)
}

pub(crate) fn version() -> &'static str {
    host().version
}

pub(crate) fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if (host().is_person_window)(webview.label()) {
        Ok(())
    } else {
        Err("Only a profile's window can do this.".into())
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
mod tests {
    use super::*;

    fn is_person_window(label: &str) -> bool {
        label
            .strip_prefix("window-")
            .filter(|number| !number.starts_with('0'))
            .and_then(|number| number.parse::<u32>().ok())
            .is_some_and(|number| number > 0)
    }

    fn home(env_key: &str, default_dir: &str) -> PathBuf {
        if let Some(value) = std::env::var_os(env_key).filter(|value| !value.is_empty()) {
            return PathBuf::from(value);
        }
        std::env::var_os("HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(dirs::home_dir)
            .unwrap_or_default()
            .join(default_dir)
    }

    fn plugin_skills_dirs(codex_home: &Path) -> Vec<(PathBuf, &'static str)> {
        let mut out = Vec::new();
        let mut stack = vec![(codex_home.join("plugins").join("cache"), 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for path in entries.flatten().map(|entry| entry.path()) {
                if !path.is_dir() {
                    continue;
                }
                if path.file_name().is_some_and(|name| name == "skills") {
                    out.push((path, "plugin"));
                } else if depth < 8 {
                    stack.push((path, depth + 1));
                }
            }
        }
        out.sort();
        out
    }

    pub(super) static BARE: Host = Host {
        version: "0.0.0-test",
        is_person_window,
        read_picked: |path| std::fs::read(path).map_err(|error| error.to_string()),
        find_program: |name| which::which(name).ok(),
        search_path: || std::env::var_os("PATH").unwrap_or_default(),
        command_for: |path| tokio::process::Command::new(path),
        engine_bin: |_, engine| engine.to_string(),
        installed: |_| false,
        engine_busy: |_| false,
        codex_home: || home("CODEX_HOME", ".codex"),
        codex_plugin_skills_dirs: plugin_skills_dirs,
        unpack_bundle: |_| Box::pin(async { Err("No registry in tests.".to_string()) }),
        codex_app_server_call: |_, _, _| Box::pin(async { Err(AppServerError::NotInstalled) }),
    };
}
