// Adapted from Freefall (MIT, Copyright (c) 2026 Walid Boulanouar) Six Clocks telemetry design.
//! Six Clocks latency telemetry for every desktop action, logged to local JSONL
//! (`freefall-clocks.jsonl`) and kept in a recent ring buffer for live inspection.
//!
//! Clocks:
//! 1. `observation_ms`  — VAD pause + STT + screen/AX capture
//! 2. `transport_ms`    — local routing / IPC dispatch overhead
//! 3. `inference_ms`    — model time-to-first-action
//! 4. `dispatch_ms`     — safety gate + confirmation wait
//! 5. `app_response_ms` — OS / AX / overlay action execution
//! 6. `feedback_ms`     — total turn wrap-up and reply feedback

use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const LOG_FILE: &str = "freefall-clocks.jsonl";
const MAX_RECENT: usize = 25;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SixClocks {
    pub observation_ms: u64,
    pub transport_ms: u64,
    pub inference_ms: u64,
    pub dispatch_ms: u64,
    pub app_response_ms: u64,
    pub feedback_ms: u64,
    /// Convenience summary: elapsed ms from finished speech (t=0) to first action start.
    pub start_of_action_ms: Option<u64>,
    /// Convenience summary: elapsed ms from finished speech (t=0) to action completed.
    pub completed_action_ms: Option<u64>,
    /// Convenience summary: total elapsed ms from finished speech (t=0) to turn end.
    pub total_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SixClocksEntry {
    pub timestamp_ms: u64,
    pub prompt: String,
    pub mode: String,
    pub route: String,
    pub engine_id: Option<String>,
    pub outcome: String,
    pub clocks: SixClocks,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static RECENT: LazyLock<Mutex<VecDeque<SixClocksEntry>>> =
    LazyLock::new(|| Mutex::new(VecDeque::with_capacity(MAX_RECENT)));

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

fn log_path() -> Option<PathBuf> {
    APP.get()?
        .path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join(LOG_FILE))
}

pub(crate) fn record(
    prompt: &str,
    mode: &str,
    route: &str,
    engine_id: Option<&str>,
    outcome: &str,
    clocks: SixClocks,
) -> SixClocksEntry {
    let timestamp_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let entry = SixClocksEntry {
        timestamp_ms,
        prompt: prompt.chars().take(160).collect(),
        mode: mode.to_string(),
        route: route.to_string(),
        engine_id: engine_id.map(str::to_string),
        outcome: outcome.to_string(),
        clocks,
    };

    if let Ok(mut buf) = RECENT.lock() {
        if buf.len() >= MAX_RECENT {
            buf.pop_front();
        }
        buf.push_back(entry.clone());
    }

    if let Some(path) = log_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(line) = serde_json::to_string(&entry) {
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(file, "{line}");
            }
        }
    }

    entry
}

pub(crate) fn recent() -> Vec<SixClocksEntry> {
    RECENT
        .lock()
        .map(|buf| buf.iter().rev().cloned().collect())
        .unwrap_or_default()
}
