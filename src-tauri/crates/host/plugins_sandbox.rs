#![allow(dead_code)]
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const MAX_CONCURRENT_WORKERS: usize = 32;
pub const CRASH_WINDOW: Duration = Duration::from_secs(10);
pub const MAX_CRASHES_IN_WINDOW: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerRuntimeKind {
    Wasm,
    JsWasm,
    Node,
    Bun,
    Native,
}

pub fn validate_runtime_name(runtime: &str) -> Result<WorkerRuntimeKind, String> {
    match runtime.trim().to_ascii_lowercase().as_str() {
        "wasm" => Ok(WorkerRuntimeKind::Wasm),
        "js-wasm" => Ok(WorkerRuntimeKind::JsWasm),
        "node" | "nodejs" => Ok(WorkerRuntimeKind::Node),
        "bun" => Ok(WorkerRuntimeKind::Bun),
        "native" | "herdr-native" | "binary" | "exec" | "sh" | "bash" | "python" | "python3"
        | "deno" => Ok(WorkerRuntimeKind::Native),
        other => Err(format!("unsupported plugin worker runtime {other:?}")),
    }
}

pub fn is_elevated_trust(kind: WorkerRuntimeKind) -> bool {
    matches!(
        kind,
        WorkerRuntimeKind::Node | WorkerRuntimeKind::Bun | WorkerRuntimeKind::Native
    )
}

pub fn validate_positional_arg(arg: &str) -> Result<(), String> {
    if arg.is_empty() {
        return Err("argument cannot be empty".into());
    }
    if arg.starts_with('-') {
        return Err(format!("leading-dash argument injection refused: {arg:?}"));
    }
    if arg.bytes().any(|b| b == 0 || (b < 0x20 && b != b'\t')) {
        return Err("argument contains control or NUL characters".into());
    }
    Ok(())
}

pub fn seatbelt_profile(plugin_dir: &Path, allow_network: bool) -> String {
    let escaped = plugin_dir
        .display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\n', '\r'], "");
    let net_rule = if allow_network {
        "(allow network-outbound)"
    } else {
        "(deny network*)"
    };
    format!(
        "(version 1)\n\
         (deny default)\n\
         (allow process-exec)\n\
         (allow file-read* (subpath \"/usr\") (subpath \"/System\") (subpath \"/opt/homebrew\") (subpath \"{escaped}\"))\n\
         (allow file-write* (subpath \"{escaped}\"))\n\
         {net_rule}\n"
    )
}

pub fn resolve_js_wasm_guest() -> Option<PathBuf> {
    std::env::var_os("MISTY_JS_WASM_GUEST")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
}

#[derive(Default)]
pub struct CrashTracker {
    history: HashMap<String, VecDeque<Instant>>,
}

impl CrashTracker {
    pub fn record_crash(&mut self, plugin: &str, now: Instant) -> bool {
        let entry = self.history.entry(plugin.to_owned()).or_default();
        while entry
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) > CRASH_WINDOW)
        {
            entry.pop_front();
        }
        entry.push_back(now);
        entry.len() >= MAX_CRASHES_IN_WINDOW
    }

    pub fn is_circuit_open(&mut self, plugin: &str, now: Instant) -> bool {
        let Some(entry) = self.history.get_mut(plugin) else {
            return false;
        };
        while entry
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) > CRASH_WINDOW)
        {
            entry.pop_front();
        }
        entry.len() >= MAX_CRASHES_IN_WINDOW
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_leading_dash_and_nul_args_and_generates_seatbelt_profile() {
        assert!(validate_positional_arg("safe-name").is_ok());
        assert!(validate_positional_arg("--exec=evil").is_err());
        assert!(validate_positional_arg("bad\0arg").is_err());

        let denied = seatbelt_profile(Path::new("/tmp/plugin"), false);
        assert!(denied.contains("(deny network*)"));
        assert!(denied.contains("/tmp/plugin"));

        let allowed = seatbelt_profile(Path::new("/tmp/plugin"), true);
        assert!(allowed.contains("(allow network-outbound)"));
    }

    #[test]
    fn crash_tracker_opens_circuit_after_three_crashes_and_recovers_after_window() {
        let mut tracker = CrashTracker::default();
        let t0 = Instant::now();
        assert!(!tracker.record_crash("flaky", t0));
        assert!(!tracker.record_crash("flaky", t0 + Duration::from_secs(1)));
        assert!(tracker.record_crash("flaky", t0 + Duration::from_secs(2)));
        assert!(tracker.is_circuit_open("flaky", t0 + Duration::from_secs(3)));
        assert!(!tracker.is_circuit_open("flaky", t0 + CRASH_WINDOW + Duration::from_secs(3)));
    }
}
