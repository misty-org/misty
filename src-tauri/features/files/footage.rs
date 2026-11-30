//! Footage tools for a video on this computer, run by FFmpeg from Misty's registry (or one already
//! on the computer): find its shots by how much the picture changes, make a 720p proxy that
//! previews play instead of the original, and export those shots as a timeline (FCPXML and EDL)
//! beside the video. What each makes lives in Misty's data under `footage/<key>`, keyed by the
//! video's path, size and time, so a changed video is read again. On macOS FFmpeg runs confined:
//! no network, and writes only into that folder.
use std::path::{Path, PathBuf};
use std::process::Stdio;

use base64::Engine as _;
use jobs::{Job, JobContext, JobError, JobFuture, Outcome, Unit};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, BufReader};

const SCENE: f32 = 0.3;
const MOST_FRAMES: usize = 48;
const SHOTS: &str = "shots.json";
const PROXY: &str = "proxy.mp4";

#[cfg(target_os = "macos")]
const PROFILE: &str = r#"
(version 1)
(allow default)
(deny network*)
(deny file-write*)
(allow file-write* (subpath (param "OUT")) (subpath "/private/var/folders")
  (literal "/dev/null") (literal "/dev/tty") (literal "/dev/dtracehelper"))
"#;

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn fail(reason: impl std::fmt::Display) -> JobError {
    JobError::failed(reason)
}

pub(crate) fn program() -> Option<PathBuf> {
    crate::registry::tools::tool_path("ffmpeg")
        .or_else(|| crate::registry::tools::found_elsewhere("ffmpeg"))
}

fn key_of(path: &Path) -> Result<String, String> {
    let meta = file_access::fs::metadata(path).map_err(text)?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |at| at.as_millis());
    let mut hash = Sha256::new();
    hash.update(path.to_string_lossy().as_bytes());
    hash.update(meta.len().to_le_bytes());
    hash.update(modified.to_le_bytes());
    Ok(hash.finalize()[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn out_dir(key: &str) -> Result<PathBuf, String> {
    let dir = file_access::paths::misty_shared_dir("footage")
        .ok_or_else(|| "Misty has no folder for footage.".to_string())?
        .join(key);
    file_access::fs::create_dir_all(&dir).map_err(text)?;
    Ok(dir)
}

fn command(program: &Path, out: &Path) -> Result<tokio::process::Command, String> {
    #[cfg(target_os = "macos")]
    {
        let out = file_access::resolve_real_path(out).map_err(text)?;
        let mut command = tokio::process::Command::new(sandbox::macos::SANDBOX_EXEC);
        command
            .args(sandbox::macos::arguments(PROFILE, &[("OUT", &out)]))
            .arg(program);
        Ok(command)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = out;
        Ok(tokio::process::Command::new(program))
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    start: f64,
    #[serde(default)]
    frame: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shots {
    duration: f64,
    fps: f64,
    width: u32,
    height: u32,
    shots: Vec<Shot>,
}

fn seconds(clock: &str) -> Option<f64> {
    let mut parts = clock.trim().split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let rest: f64 = parts.next()?.parse().ok()?;
    Some(hours * 3600.0 + minutes * 60.0 + rest)
}

fn read_header(line: &str, into: &mut Shots) {
    if let Some(at) = line.find("Duration: ") {
        if let Some(clock) = line[at + 10..].split(',').next() {
            into.duration = seconds(clock).unwrap_or(into.duration);
        }
    }
    if line.contains("Video:") && into.width == 0 {
        for word in line.split([',', ' ']) {
            if let Some((width, height)) = word.split_once('x') {
                if let (Ok(width), Ok(height)) = (width.parse(), height.parse::<u32>()) {
                    if width > 0 && height > 0 {
                        into.width = width;
                        into.height = height;
                        break;
                    }
                }
            }
        }
        let words: Vec<&str> = line
            .split([',', ' '])
            .filter(|word| !word.is_empty())
            .collect();
        for pair in words.windows(2) {
            if pair[1] == "fps" {
                into.fps = pair[0].parse().unwrap_or(into.fps);
            }
        }
    }
}

async fn run_ffmpeg(
    cx: &JobContext,
    program: &Path,
    out: &Path,
    args: &[String],
    mut on_line: impl FnMut(&str),
) -> Result<(), JobError> {
    let mut command = command(program, out).map_err(JobError::failed)?;
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command
        .spawn()
        .map_err(|_| JobError::failed("Misty couldn't start FFmpeg."))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let mut progress = stdout.map(|out| BufReader::new(out).lines());
    let mut said = stderr.map(|err| BufReader::new(err).lines());
    loop {
        cx.check()?;
        tokio::select! {
            line = async { match progress.as_mut() { Some(lines) => lines.next_line().await, None => std::future::pending().await } } => {
                match line {
                    Ok(Some(line)) => {
                        if let Some(ms) = line.strip_prefix("out_time_ms=").and_then(|ms| ms.parse::<u64>().ok()) {
                            cx.set_done(ms / 1000, None);
                        }
                    }
                    _ => progress = None,
                }
            }
            line = async { match said.as_mut() { Some(lines) => lines.next_line().await, None => std::future::pending().await } } => {
                match line {
                    Ok(Some(line)) => on_line(&line),
                    _ => said = None,
                }
            }
        }
        if progress.is_none() && said.is_none() {
            break;
        }
    }
    let status = child
        .wait()
        .await
        .map_err(|_| JobError::failed("FFmpeg stopped."))?;
    if status.success() {
        Ok(())
    } else {
        Err(JobError::failed("FFmpeg couldn't read this video."))
    }
}

fn video_path(path: &str) -> Result<PathBuf, String> {
    let full = crate::files::asked_path(path)?;
    if !file_access::fs::is_file(&full) {
        return Err("That video isn't there any more.".into());
    }
    Ok(full)
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ShotsJob {
    path: String,
    name: String,
}

impl ShotsJob {
    async fn work(&mut self, cx: &JobContext) -> Result<Value, JobError> {
        let program = program().ok_or_else(|| fail("Get FFmpeg in Explore first."))?;
        let video = video_path(&self.path).map_err(fail)?;
        let out = out_dir(&key_of(&video).map_err(fail)?).map_err(fail)?;
        let mut found = Shots::default();
        let mut starts = vec![0.0f64];
        let args: Vec<String> = [
            "-hide_banner",
            "-nostdin",
            "-progress",
            "pipe:1",
            "-nostats",
            "-i",
        ]
        .iter()
        .map(|arg| (*arg).to_owned())
        .chain([
            video.display().to_string(),
            "-an".into(),
            "-filter:v".into(),
            format!("select='gt(scene,{SCENE})',showinfo"),
            "-f".into(),
            "null".into(),
            "-".into(),
        ])
        .collect();
        run_ffmpeg(cx, &program, &out, &args, |line| {
            read_header(line, &mut found);
            if found.duration > 0.0 && cx.progress().total == 0 {
                cx.set_total((found.duration * 1000.0) as u64, Unit::Items);
            }
            if line.contains("Parsed_showinfo") {
                if let Some(at) = line.find("pts_time:") {
                    let value = line[at + 9..].split_whitespace().next().unwrap_or("");
                    if let Ok(start) = value.parse::<f64>() {
                        starts.push(start);
                    }
                }
            }
        })
        .await?;
        starts.sort_by(f64::total_cmp);
        starts.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        found.shots = starts
            .into_iter()
            .map(|start| Shot { start, frame: None })
            .collect();
        for (index, shot) in found.shots.iter_mut().enumerate().take(MOST_FRAMES) {
            cx.check()?;
            let frame = out.join(format!("shot-{index:03}.jpg"));
            let args: Vec<String> = vec![
                "-hide_banner".into(),
                "-nostdin".into(),
                "-y".into(),
                "-ss".into(),
                format!("{:.3}", shot.start + 0.1),
                "-i".into(),
                video.display().to_string(),
                "-frames:v".into(),
                "1".into(),
                "-vf".into(),
                "scale=320:-2".into(),
                "-q:v".into(),
                "5".into(),
                frame.display().to_string(),
            ];
            if run_ffmpeg(cx, &program, &out, &args, |_| ()).await.is_ok() {
                shot.frame = Some(frame.display().to_string());
            }
        }
        let saved = serde_json::to_string(&found).map_err(|error| fail(text(error)))?;
        file_access::fs::write(out.join(SHOTS), saved).map_err(|error| fail(text(error)))?;
        Ok(json!(found.shots.len()))
    }
}

impl Job for ShotsJob {
    const KIND: &'static str = "files.footage.shots";
    const RESUMABLE: bool = false;
    const MAX_RUNNING: usize = 1;

    fn label(&self) -> String {
        format!("Finding the shots in \u{201c}{}\u{201d}", self.name)
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(self.work(cx))
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ProxyJob {
    path: String,
    name: String,
}

impl ProxyJob {
    async fn work(&mut self, cx: &JobContext) -> Result<Value, JobError> {
        let program = program().ok_or_else(|| fail("Get FFmpeg in Explore first."))?;
        let video = video_path(&self.path).map_err(fail)?;
        let out = out_dir(&key_of(&video).map_err(fail)?).map_err(fail)?;
        let making = out.join("proxy.partial.mp4");
        let args: Vec<String> = [
            "-hide_banner",
            "-nostdin",
            "-y",
            "-progress",
            "pipe:1",
            "-nostats",
            "-i",
        ]
        .iter()
        .map(|arg| (*arg).to_owned())
        .chain([
            video.display().to_string(),
            "-vf".into(),
            "scale=-2:'min(720,ih)'".into(),
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "veryfast".into(),
            "-crf".into(),
            "23".into(),
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            "128k".into(),
            "-movflags".into(),
            "+faststart".into(),
            making.display().to_string(),
        ])
        .collect();
        let mut header = Shots::default();
        run_ffmpeg(cx, &program, &out, &args, |line| {
            read_header(line, &mut header);
            if header.duration > 0.0 && cx.progress().total == 0 {
                cx.set_total((header.duration * 1000.0) as u64, Unit::Items);
            }
        })
        .await?;
        let proxy = out.join(PROXY);
        file_access::fs::rename(&making, &proxy).map_err(|error| fail(text(error)))?;
        Ok(json!(proxy.display().to_string()))
    }
}

impl Job for ProxyJob {
    const KIND: &'static str = "files.footage.proxy";
    const RESUMABLE: bool = false;
    const MAX_RUNNING: usize = 1;

    fn label(&self) -> String {
        format!("Making a proxy of \u{201c}{}\u{201d}", self.name)
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(self.work(cx))
    }
}

async fn run_job<J: Job>(job: J) -> Result<Value, String> {
    let jobs = crate::background::jobs()?;
    let id = jobs.dispatch(job).map_err(text)?;
    match jobs.wait(id).await {
        Outcome::Completed(value) => Ok(value),
        Outcome::Cancelled => Err("It was stopped.".into()),
        Outcome::Failed(reason) => Err(reason),
    }
}

fn saved_shots(video: &Path) -> Option<Shots> {
    let out = file_access::paths::misty_shared_dir("footage")?.join(key_of(video).ok()?);
    serde_json::from_str(&file_access::fs::read_to_string(out.join(SHOTS)).ok()?).ok()
}

fn proxy_of(video: &Path) -> Option<PathBuf> {
    let out = file_access::paths::misty_shared_dir("footage")?.join(key_of(video).ok()?);
    let proxy = out.join(PROXY);
    file_access::fs::is_file(&proxy).then_some(proxy)
}

pub(crate) fn shots_for_agent(video: &Path) -> Result<Value, String> {
    Ok(match saved_shots(video) {
        Some(found) => json!({
            "duration": found.duration,
            "shots": found.shots.iter().map(|shot| shot.start).collect::<Vec<_>>(),
        }),
        None => json!({ "shots": [] }),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShownShot {
    start: f64,
    frame: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FootageInfo {
    ready: bool,
    duration: Option<f64>,
    shots: Option<Vec<ShownShot>>,
    proxy: Option<String>,
}

fn data_url(path: &str) -> Option<String> {
    let bytes = file_access::fs::read(path).ok()?;
    Some(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[tauri::command]
pub async fn footage_info(webview: tauri::Webview, path: String) -> Result<FootageInfo, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let video = video_path(&path)?;
        let found = saved_shots(&video);
        Ok(FootageInfo {
            ready: program().is_some(),
            duration: found.as_ref().map(|found| found.duration),
            shots: found.map(|found| {
                found
                    .shots
                    .into_iter()
                    .map(|shot| ShownShot {
                        start: shot.start,
                        frame: shot.frame.as_deref().and_then(data_url),
                    })
                    .collect()
            }),
            proxy: proxy_of(&video).map(|proxy| proxy.display().to_string()),
        })
    })
    .await
}

#[tauri::command]
pub async fn footage_find_shots(webview: tauri::Webview, path: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    let video = video_path(&path)?;
    run_job(ShotsJob {
        name: name_of(&video),
        path,
    })
    .await
    .map(|_| ())
}

#[tauri::command]
pub async fn footage_make_proxy(webview: tauri::Webview, path: String) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    let video = video_path(&path)?;
    let made = run_job(ProxyJob {
        name: name_of(&video),
        path,
    })
    .await?;
    Ok(made.as_str().unwrap_or_default().to_owned())
}

fn timebase(fps: f64) -> (u64, u64, u64) {
    let rounded = fps.round().max(1.0) as u64;
    if (fps - rounded as f64).abs() > 0.01 {
        (1001, rounded * 1000, rounded)
    } else {
        (100, rounded * 100, rounded)
    }
}

fn timecode(frames: u64, base: u64) -> String {
    let (seconds, frame) = (frames / base, frames % base);
    format!(
        "{:02}:{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        frame
    )
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn timelines(video: &Path, found: &Shots) -> (String, String) {
    let name = name_of(video);
    let fps = if found.fps > 0.0 { found.fps } else { 25.0 };
    let (num, den, base) = timebase(fps);
    let frames_at = |seconds: f64| (seconds * den as f64 / num as f64).round() as u64;
    let total = frames_at(found.duration).max(1);
    let spans: Vec<(u64, u64)> = found
        .shots
        .iter()
        .enumerate()
        .map(|(index, shot)| {
            let start = frames_at(shot.start).min(total);
            let end = found
                .shots
                .get(index + 1)
                .map_or(total, |next| frames_at(next.start).min(total));
            (start, end.max(start))
        })
        .filter(|(start, end)| end > start)
        .collect();
    let mut edl = format!("TITLE: {name} shots\nFCM: NON-DROP FRAME\n\n");
    for (index, (start, end)) in spans.iter().enumerate() {
        edl.push_str(&format!(
            "{:03}  AX       V     C        {} {} {} {}\n* FROM CLIP NAME: {name}\n\n",
            index + 1,
            timecode(*start, base),
            timecode(*end, base),
            timecode(*start, base),
            timecode(*end, base),
        ));
    }
    let time = |frames: u64| format!("{}/{}s", frames * num, den);
    let source = url::Url::from_file_path(video)
        .map(|url| url.to_string())
        .unwrap_or_default();
    let mut clips = String::new();
    for (index, (start, end)) in spans.iter().enumerate() {
        clips.push_str(&format!(
            "          <asset-clip ref=\"r2\" name=\"Shot {}\" offset=\"{}\" start=\"{}\" duration=\"{}\"/>\n",
            index + 1,
            time(*start),
            time(*start),
            time(end - start),
        ));
    }
    let title = escape(&format!("{name} shots"));
    let fcpxml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE fcpxml>\n<fcpxml version=\"1.9\">\n  <resources>\n    \
<format id=\"r1\" frameDuration=\"{num}/{den}s\" width=\"{}\" height=\"{}\"/>\n    \
<asset id=\"r2\" name=\"{}\" start=\"0s\" duration=\"{}\" hasVideo=\"1\" hasAudio=\"1\" format=\"r1\">\n      \
<media-rep kind=\"original-media\" src=\"{}\"/>\n    </asset>\n  </resources>\n  <library>\n    <event name=\"{title}\">\n      \
<project name=\"{title}\">\n        <sequence format=\"r1\" duration=\"{}\" tcStart=\"0s\">\n          <spine>\n{clips}          \
</spine>\n        </sequence>\n      </project>\n    </event>\n  </library>\n</fcpxml>\n",
        found.width.max(1),
        found.height.max(1),
        escape(&name),
        time(total),
        escape(&source),
        time(total),
    );
    (fcpxml, edl)
}

#[tauri::command]
pub async fn footage_export_timeline(
    webview: tauri::Webview,
    path: String,
) -> Result<Vec<String>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(move || {
        let video = video_path(&path)?;
        let found = saved_shots(&video).ok_or("Find the shots first.")?;
        let folder = video.parent().ok_or("That video has no folder.")?;
        let stem = video
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Video".into());
        let (fcpxml, edl) = timelines(&video, &found);
        let mut written = Vec::new();
        let checked = crate::files::gated::dir(
            folder,
            file_access::Access::Write,
            file_access::disk::walk::WalkFor::Person,
        )
        .map_err(text)?;
        for (extension, body) in [("fcpxml", fcpxml), ("edl", edl)] {
            let (name, mut file) = crate::files::gated::create_file_keep_both(
                &checked,
                &format!("{stem} shots.{extension}"),
            )
            .map_err(text)?;
            std::io::Write::write_all(&mut file, body.as_bytes()).map_err(text)?;
            written.push(folder.join(name).display().to_string());
        }
        Ok(written)
    })
    .await
}
