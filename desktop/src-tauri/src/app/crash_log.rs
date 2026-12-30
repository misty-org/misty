use std::backtrace::Backtrace;
use std::io::Write;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use misty_core::files::fs;

const KEEP_BYTES: u64 = 1024 * 1024;
const DESKTOP_LOG_FILE: &str = "desktop.log";
const LOG_LEVEL_FILE: &str = "log_level.txt";

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Error = 1,
    Warn = 2,
    Info = 3,
    Debug = 4,
    Trace = 5,
}

impl LogLevel {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "error" => Some(Self::Error),
            "warn" => Some(Self::Warn),
            "info" => Some(Self::Info),
            "debug" => Some(Self::Debug),
            "trace" => Some(Self::Trace),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
        }
    }

    fn from_u8(val: u8) -> Self {
        match val {
            1 => Self::Error,
            2 => Self::Warn,
            4 => Self::Debug,
            5 => Self::Trace,
            _ => Self::Info,
        }
    }
}

static LOG: OnceLock<Mutex<fs::File>> = OnceLock::new();
static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static APP_LOG: OnceLock<Mutex<fs::File>> = OnceLock::new();
static APP_LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static CURRENT_LOG_LEVEL: AtomicU8 = AtomicU8::new(LogLevel::Info as u8);

pub fn current_log_level() -> LogLevel {
    LogLevel::from_u8(CURRENT_LOG_LEVEL.load(Ordering::Relaxed))
}

pub fn reload_log_level(level: LogLevel) {
    CURRENT_LOG_LEVEL.store(level as u8, Ordering::SeqCst);
}

#[allow(dead_code)]
pub fn log_enabled(level: LogLevel) -> bool {
    level <= current_log_level()
}

pub fn write_log(level: LogLevel, target: &str, message: &str) {
    if !log_enabled(level) {
        return;
    }
    let Some(log) = APP_LOG.get() else {
        return;
    };
    let Ok(mut file) = log.try_lock() else {
        return;
    };
    let line = format!(
        "{} [{}] {}: {}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f %z"),
        level.as_str().to_ascii_uppercase(),
        target,
        message.replace(['\r', '\n'], " "),
    );
    let _ = file.write_all(line.as_bytes());
    let _ = file.flush();
}

fn read_saved_log_level(folder: &Path) -> LogLevel {
    let path = folder.join(LOG_LEVEL_FILE);
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| LogLevel::parse(&raw))
        .unwrap_or(LogLevel::Info)
}

pub fn install(home: &Path) {
    let folder = home.join("logs");
    let path = folder.join("crash.log");
    if fs::create_dir_all(&folder).is_err() {
        return;
    }
    let initial_level = read_saved_log_level(&folder);
    reload_log_level(initial_level);

    let desktop_log_path = folder.join(DESKTOP_LOG_FILE);
    if APP_LOG.get().is_none() {
        if fs::metadata(&desktop_log_path).is_ok_and(|meta| meta.len() > KEEP_BYTES) {
            let _ = fs::rename(&desktop_log_path, folder.join("desktop.1.log"));
        }
        if let Ok(app_file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&desktop_log_path)
        {
            if APP_LOG.set(Mutex::new(app_file)).is_ok() {
                let _ = APP_LOG_PATH.set(desktop_log_path);
                write_log(
                    LogLevel::Info,
                    "app",
                    &format!(
                        "Misty {} logging initialized (level={})",
                        env!("CARGO_PKG_VERSION"),
                        initial_level.as_str()
                    ),
                );
            }
        }
    }

    if fs::metadata(&path).is_ok_and(|meta| meta.len() > KEEP_BYTES) {
        let _ = fs::rename(&path, folder.join("crash.1.log"));
    }
    let Ok(file) = fs::OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    if LOG.set(Mutex::new(file)).is_err() {
        return;
    }
    let _ = LOG_PATH.set(path.clone());
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write_entry(info);
        previous(info);
    }));
}

fn write_entry(info: &PanicHookInfo<'_>) {
    let Some(log) = LOG.get() else {
        return;
    };
    let Ok(mut file) = log.try_lock() else {
        return;
    };
    let thread = std::thread::current();
    let message = info
        .payload()
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_owned());
    let place = info
        .location()
        .map(|at| format!("{}:{}:{}", at.file(), at.line(), at.column()))
        .unwrap_or_else(|| "unknown place".to_owned());
    let entry = format!(
        "=== {} Misty {} panicked on thread {} at {place}\n{message}\n{}\n\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f %z"),
        env!("CARGO_PKG_VERSION"),
        thread.name().unwrap_or("(unnamed)"),
        Backtrace::force_capture(),
    );
    let _ = file.write_all(entry.as_bytes());
    let _ = file.flush();
}

#[tauri::command]
pub fn app_reveal_crash_log(webview: tauri::Webview, app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can show the log".into());
    }
    let path = LOG_PATH.get().ok_or("There is no log on this device")?;
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|error| error.to_string())
}

fn logs_folder() -> Result<PathBuf, String> {
    if let Some(p) = LOG_PATH.get().and_then(|p| p.parent()) {
        return Ok(p.to_path_buf());
    }
    let root = misty_core::protocol::paths::misty_root()
        .ok_or_else(|| "Could not resolve Misty data folder.".to_owned())?;
    let folder = root.join("logs");
    let _ = fs::create_dir_all(&folder);
    Ok(folder)
}

fn app_log_level_get(webview: tauri::Webview) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can read log settings.".into());
    }
    let folder = logs_folder()?;
    let level = read_saved_log_level(&folder);
    reload_log_level(level);
    Ok(level.as_str().to_owned())
}

#[tauri::command]
pub fn app_log_level_set(webview: tauri::Webview, level: String) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can change log settings.".into());
    }
    let parsed = LogLevel::parse(&level)
        .ok_or_else(|| "Log level must be error, warn, info, debug, or trace.".to_owned())?;
    let normalized = parsed.as_str().to_owned();
    let folder = logs_folder()?;
    let _ = fs::create_dir_all(&folder);
    fs::write(folder.join(LOG_LEVEL_FILE), format!("{normalized}\n"))
        .map_err(|err| format!("Could not save log level: {err}"))?;
    reload_log_level(parsed);
    write_log(
        LogLevel::Info,
        "logging",
        &format!("Log level reloaded live to {normalized}"),
    );
    Ok(normalized)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppLogTailResponse {
    pub path: String,
    pub level: String,
    pub lines: Vec<String>,
}

/// Scans `<root>/shared/host/*/*/host.log` and returns the regular `host.log` file with the
/// newest modification timestamp, refusing symlinks at every level.
pub(crate) fn newest_host_log(root: &Path) -> Option<PathBuf> {
    let host_base = root
        .join("shared")
        .join(misty_core::protocol::paths::HOST_FOLDER);
    let base_meta = fs::symlink_metadata(&host_base).ok()?;
    if base_meta.file_type().is_symlink() || !base_meta.is_dir() {
        return None;
    }
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    let channels = fs::read_dir(&host_base).ok()?;
    for channel_entry in channels.flatten() {
        let channel_path = channel_entry.path();
        let Ok(channel_meta) = fs::symlink_metadata(&channel_path) else {
            continue;
        };
        if channel_meta.file_type().is_symlink() || !channel_meta.is_dir() {
            continue;
        }
        let Ok(sessions) = fs::read_dir(&channel_path) else {
            continue;
        };
        for session_entry in sessions.flatten() {
            let session_path = session_entry.path();
            let Ok(session_meta) = fs::symlink_metadata(&session_path) else {
                continue;
            };
            if session_meta.file_type().is_symlink() || !session_meta.is_dir() {
                continue;
            }
            let log_path = session_path.join(misty_core::protocol::paths::LOG_FILE);
            let Ok(log_meta) = fs::symlink_metadata(&log_path) else {
                continue;
            };
            if log_meta.file_type().is_symlink() || !log_meta.file_type().is_file() {
                continue;
            }
            let mtime = log_meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let replace = match &newest {
                None => true,
                Some((best_time, best_path)) => {
                    mtime > *best_time || (mtime == *best_time && log_path > *best_path)
                }
            };
            if replace {
                newest = Some((mtime, log_path));
            }
        }
    }
    newest.map(|(_, path)| path)
}

#[tauri::command]
pub fn app_read_log_tail(
    webview: tauri::Webview,
    lines: Option<usize>,
) -> Result<AppLogTailResponse, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can read logs.".into());
    }
    let limit = lines.unwrap_or(100).clamp(1, 500);
    let level = app_log_level_get(webview)?;
    let folder = logs_folder()?;
    let mut candidates: Vec<PathBuf> = vec![
        LOG_PATH
            .get()
            .cloned()
            .unwrap_or_else(|| folder.join("crash.log")),
        APP_LOG_PATH
            .get()
            .cloned()
            .unwrap_or_else(|| folder.join(DESKTOP_LOG_FILE)),
        folder.join(misty_core::protocol::paths::LOG_FILE),
    ];
    let mut push_unique = |path: PathBuf| {
        if !candidates.contains(&path) {
            candidates.push(path);
        }
    };
    if let Some(root) = misty_core::files::paths::misty_root_dir() {
        if let Some(host_log) = newest_host_log(&root) {
            push_unique(host_log);
        }
    }
    if let Some(root) = misty_core::protocol::paths::misty_root() {
        if let Some(host_log) = newest_host_log(&root) {
            push_unique(host_log);
        }
        push_unique(root.join(misty_core::protocol::paths::LOG_FILE));
    }
    #[cfg(not(test))]
    if let Ok(paths) = crate::host::current_paths() {
        push_unique(paths.log);
    }

    let mut chosen = candidates[0].clone();
    let mut combined: Vec<String> = Vec::new();
    for path in &candidates {
        let Ok(meta) = fs::symlink_metadata(path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            continue;
        }
        if let Ok(text) = fs::read_to_string(path) {
            if !text.trim().is_empty() {
                chosen = path.clone();
                combined.extend(text.lines().map(str::to_owned));
            }
        }
    }
    let start = combined.len().saturating_sub(limit);
    Ok(AppLogTailResponse {
        path: chosen.display().to_string(),
        level,
        lines: combined[start..].to_vec(),
    })
}

#[tauri::command]
pub fn app_write_heap_snapshot(
    webview: tauri::Webview,
    app: tauri::AppHandle,
    js_heap_used_bytes: Option<u64>,
    js_heap_total_bytes: Option<u64>,
) -> Result<String, String> {
    use tauri_plugin_opener::OpenerExt;
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can capture a heap snapshot.".into());
    }
    let folder = logs_folder()?;
    let _ = fs::create_dir_all(&folder);
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let pid = sysinfo::Pid::from_u32(std::process::id());
    let (rss_bytes, virtual_bytes) = sys
        .process(pid)
        .map(|p| (p.memory(), p.virtual_memory()))
        .unwrap_or((0, 0));
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let out_path = folder.join(format!("heap-snapshot-{stamp}.json"));
    let payload = serde_json::json!({
        "capturedAt": chrono::Utc::now().to_rfc3339(),
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "pid": std::process::id(),
        "processRssBytes": rss_bytes,
        "processVirtualBytes": virtual_bytes,
        "jsHeapUsedBytes": js_heap_used_bytes,
        "jsHeapTotalBytes": js_heap_total_bytes,
    });
    fs::write(
        &out_path,
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    )
    .map_err(|err| format!("Could not write heap snapshot: {err}"))?;
    let _ = app.opener().reveal_item_in_dir(&out_path);
    Ok(out_path.display().to_string())
}

#[cfg(test)]
#[path = "crash_log_tests.rs"]
mod tests;
