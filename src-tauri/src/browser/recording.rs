use base64::Engine as _;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::Duration,
};
use tauri::{AppHandle, Manager};

use crate::browser::webview_label;

const DEFAULT_FPS: u32 = 2;
const MAX_FPS: u32 = 10;
const MAX_RECORDING_SECS: u64 = 600;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserRecordingStartRequest {
    pub tab_id: Option<String>,
    #[serde(default)]
    pub window_title: Option<String>,
    #[serde(default)]
    pub fps: Option<u32>,
    #[serde(default)]
    pub format: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserRecordingStopRequest {
    pub recording_id: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BrowserRecordingStatusRequest {
    pub recording_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStatus {
    pub recording_id: String,
    pub tab_id: Option<String>,
    pub active: bool,
    pub started_at: String,
    pub elapsed_ms: u64,
    pub frame_count: usize,
    pub fps: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingArtifact {
    pub recording_id: String,
    pub tab_id: Option<String>,
    pub started_at: String,
    pub ended_at: String,
    pub duration_ms: u64,
    pub frame_count: usize,
    pub fps: u32,
    pub format: String,
    pub output_path: String,
    pub frames_dir: String,
    pub frame_files: Vec<String>,
    pub thumbnail_data_url: Option<String>,
}

struct ActiveRecording {
    id: String,
    tab_id: Option<String>,
    started_at: DateTime<Utc>,
    fps: u32,
    format: String,
    recording_dir: PathBuf,
    frames_dir: PathBuf,
    stop_flag: Arc<AtomicBool>,
    frame_count: Arc<AtomicUsize>,
    first_thumbnail: Arc<Mutex<Option<String>>>,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
}

static RECORDINGS: OnceLock<Mutex<HashMap<String, ActiveRecording>>> = OnceLock::new();

fn recordings() -> &'static Mutex<HashMap<String, ActiveRecording>> {
    RECORDINGS.get_or_init(Mutex::default)
}

fn recordings_root(app: &AppHandle) -> Result<PathBuf, String> {
    let base = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("Couldn't resolve app data directory: {err}"))?;
    let dir = base.join("recordings");
    std::fs::create_dir_all(&dir)
        .map_err(|err| format!("Couldn't create recordings directory: {err}"))?;
    Ok(dir)
}

async fn capture_single_frame(
    app: &AppHandle,
    tab_id: Option<&str>,
    window_title: Option<&str>,
) -> Option<String> {
    if let Some(id) = tab_id {
        if let Ok(label) = webview_label(id) {
            if let Some(webview) = app.get_webview(&label) {
                #[cfg(target_os = "macos")]
                {
                    let scale = webview.window().scale_factor().ok()?;
                    let size = webview.size().ok()?.to_logical::<f64>(scale);
                    let picture = crate::browser::pages::macos::capture_webview_region_sized(
                        webview,
                        0.0,
                        0.0,
                        size.width,
                        size.height,
                        960.0,
                    )
                    .await
                    .ok()?;
                    return picture["dataUrl"].as_str().map(str::to_owned);
                }
                #[cfg(windows)]
                {
                    let picture = crate::browser::pages::windows::capture::capture(webview)
                        .await
                        .ok()?;
                    return picture["dataUrl"].as_str().map(str::to_owned);
                }
            }
        }
    }

    #[cfg(any(target_os = "macos", windows))]
    {
        let title_filter = window_title.map(str::to_owned);
        tokio::task::spawn_blocking(move || {
            let windows = xcap::Window::all().ok()?;
            let target = if let Some(ref needle) = title_filter {
                windows.into_iter().find(|w| {
                    w.title()
                        .ok()
                        .is_some_and(|t| t.to_lowercase().contains(&needle.to_lowercase()))
                })
            } else {
                windows
                    .into_iter()
                    .find(|w| w.is_minimized().ok() == Some(false) && w.width().unwrap_or(0) > 100)
            }?;
            let img = target.capture_image().ok()?;
            let mut png = Vec::new();
            image::DynamicImage::ImageRgba8(img)
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .ok()?;
            let encoded = base64::engine::general_purpose::STANDARD.encode(&png);
            Some(format!("data:image/png;base64,{encoded}"))
        })
        .await
        .ok()
        .flatten()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = window_title;
        None
    }
}

fn decode_data_url_png(data_url: &str) -> Option<Vec<u8>> {
    let (_, body) = data_url.split_once(',')?;
    base64::engine::general_purpose::STANDARD.decode(body).ok()
}

fn try_mux_frames(frames_dir: &Path, recording_dir: &Path, fps: u32, format: &str) -> Option<PathBuf> {
    let ffmpeg = which::which("ffmpeg").ok()?;
    let ext = if format.eq_ignore_ascii_case("mp4") {
        "mp4"
    } else {
        "webm"
    };
    let out_path = recording_dir.join(format!("recording.{ext}"));
    let pattern = frames_dir.join("frame_%05d.png");
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.args(["-y", "-framerate", &fps.to_string(), "-i"])
        .arg(&pattern);
    if ext == "mp4" {
        cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p"]);
    } else {
        cmd.args(["-c:v", "libvpx", "-b:v", "1M"]);
    }
    cmd.arg(&out_path);
    let status = cmd.status().ok()?;
    if status.success() && out_path.exists() {
        Some(out_path)
    } else {
        None
    }
}

fn append_recording_index(root: &Path, artifact: &RecordingArtifact) {
    let index_path = root.join("index.json");
    let mut list: Vec<RecordingArtifact> = std::fs::read(&index_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    list.retain(|item| item.recording_id != artifact.recording_id);
    list.insert(0, artifact.clone());
    list.truncate(100);
    if let Ok(encoded) = serde_json::to_vec_pretty(&list) {
        let _ = std::fs::write(index_path, encoded);
    }
}

#[tauri::command]
pub async fn browser_recording_start(
    app: AppHandle,
    request: BrowserRecordingStartRequest,
) -> Result<RecordingStatus, String> {
    let fps = request.fps.unwrap_or(DEFAULT_FPS).clamp(1, MAX_FPS);
    let format = request
        .format
        .as_deref()
        .filter(|f| matches!(*f, "webm" | "mp4" | "frames"))
        .unwrap_or("webm")
        .to_owned();
    let root = recordings_root(&app)?;
    let id = format!("rec_{}", uuid::Uuid::new_v4().simple());
    let recording_dir = root.join(&id);
    let frames_dir = recording_dir.join("frames");
    std::fs::create_dir_all(&frames_dir)
        .map_err(|err| format!("Couldn't prepare recording frames folder: {err}"))?;

    let started_at = Utc::now();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let frame_count = Arc::new(AtomicUsize::new(0));
    let first_thumbnail: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    let loop_app = app.clone();
    let loop_tab = request.tab_id.clone();
    let loop_title = request.window_title.clone();
    let loop_frames_dir = frames_dir.clone();
    let loop_stop = Arc::clone(&stop_flag);
    let loop_count = Arc::clone(&frame_count);
    let loop_thumb = Arc::clone(&first_thumbnail);
    let interval = Duration::from_millis((1000 / u64::from(fps)).max(100));

    let task = tauri::async_runtime::spawn(async move {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(MAX_RECORDING_SECS);
        while !loop_stop.load(Ordering::Relaxed) && tokio::time::Instant::now() < deadline {
            if let Some(data_url) =
                capture_single_frame(&loop_app, loop_tab.as_deref(), loop_title.as_deref()).await
            {
                if let Some(png_bytes) = decode_data_url_png(&data_url) {
                    let next_idx = loop_count.fetch_add(1, Ordering::SeqCst) + 1;
                    let frame_path = loop_frames_dir.join(format!("frame_{next_idx:05}.png"));
                    let _ = tokio::fs::write(&frame_path, &png_bytes).await;
                    if next_idx == 1 {
                        if let Ok(mut slot) = loop_thumb.lock() {
                            *slot = Some(data_url);
                        }
                    }
                }
            }
            tokio::time::sleep(interval).await;
        }
    });

    let active = ActiveRecording {
        id: id.clone(),
        tab_id: request.tab_id.clone(),
        started_at,
        fps,
        format,
        recording_dir,
        frames_dir,
        stop_flag,
        frame_count,
        first_thumbnail,
        task: Some(task),
    };

    recordings()
        .lock()
        .map_err(|_| "Recording lock poisoned.".to_owned())?
        .insert(id.clone(), active);

    Ok(RecordingStatus {
        recording_id: id,
        tab_id: request.tab_id,
        active: true,
        started_at: started_at.to_rfc3339(),
        elapsed_ms: 0,
        frame_count: 0,
        fps,
    })
}

#[tauri::command]
pub async fn browser_recording_stop(
    app: AppHandle,
    request: BrowserRecordingStopRequest,
) -> Result<RecordingArtifact, String> {
    let mut rec = recordings()
        .lock()
        .map_err(|_| "Recording lock poisoned.".to_owned())?
        .remove(&request.recording_id)
        .ok_or_else(|| "Recording session not found.".to_owned())?;

    rec.stop_flag.store(true, Ordering::SeqCst);
    if let Some(handle) = rec.task.take() {
        let _ = tokio::time::timeout(Duration::from_secs(3), handle).await;
    }

    let ended_at = Utc::now();
    let duration_ms = (ended_at - rec.started_at).num_milliseconds().max(0) as u64;
    let frame_count = rec.frame_count.load(Ordering::SeqCst);
    let thumbnail_data_url = rec.first_thumbnail.lock().ok().and_then(|slot| slot.clone());

    let frames_dir = rec.frames_dir.clone();
    let recording_dir = rec.recording_dir.clone();
    let fps = rec.fps;
    let format = rec.format.clone();

    let (final_format, output_path, frame_files) = tokio::task::spawn_blocking(move || {
        let mut files: Vec<String> = std::fs::read_dir(&frames_dir)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("png"))
            .map(|e| e.path().to_string_lossy().into_owned())
            .collect();
        files.sort();
        if !files.is_empty() && format != "frames" {
            if let Some(muxed) = try_mux_frames(&frames_dir, &recording_dir, fps, &format) {
                return (
                    format,
                    muxed.to_string_lossy().into_owned(),
                    files,
                );
            }
        }
        (
            "frames".to_owned(),
            frames_dir.to_string_lossy().into_owned(),
            files,
        )
    })
    .await
    .map_err(|err| err.to_string())?;

    let artifact = RecordingArtifact {
        recording_id: rec.id,
        tab_id: rec.tab_id,
        started_at: rec.started_at.to_rfc3339(),
        ended_at: ended_at.to_rfc3339(),
        duration_ms,
        frame_count,
        fps: rec.fps,
        format: final_format,
        output_path,
        frames_dir: rec.frames_dir.to_string_lossy().into_owned(),
        frame_files,
        thumbnail_data_url,
    };

    let manifest_path = rec.recording_dir.join("manifest.json");
    if let Ok(encoded) = serde_json::to_vec_pretty(&artifact) {
        let _ = std::fs::write(manifest_path, encoded);
    }
    if let Ok(root) = recordings_root(&app) {
        append_recording_index(&root, &artifact);
    }

    Ok(artifact)
}

#[tauri::command]
pub fn browser_recording_status(
    request: Option<BrowserRecordingStatusRequest>,
) -> Result<Vec<RecordingStatus>, String> {
    let filter_id = request.and_then(|r| r.recording_id);
    let now = Utc::now();
    let guard = recordings()
        .lock()
        .map_err(|_| "Recording lock poisoned.".to_owned())?;
    let mut list = Vec::new();
    for rec in guard.values() {
        if let Some(ref target) = filter_id {
            if &rec.id != target {
                continue;
            }
        }
        list.push(RecordingStatus {
            recording_id: rec.id.clone(),
            tab_id: rec.tab_id.clone(),
            active: !rec.stop_flag.load(Ordering::Relaxed),
            started_at: rec.started_at.to_rfc3339(),
            elapsed_ms: (now - rec.started_at).num_milliseconds().max(0) as u64,
            frame_count: rec.frame_count.load(Ordering::Relaxed),
            fps: rec.fps,
        });
    }
    Ok(list)
}

#[tauri::command]
pub fn browser_recordings_list(app: AppHandle) -> Result<Vec<RecordingArtifact>, String> {
    let root = recordings_root(&app)?;
    let index_path = root.join("index.json");
    let list: Vec<RecordingArtifact> = std::fs::read(&index_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    Ok(list)
}
