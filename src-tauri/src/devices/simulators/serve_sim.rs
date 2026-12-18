// Adapted from Orca src/main/emulator/{serve-sim-execution,serve-sim-detached-session,mjpeg-frame-parser,emulator-gesture-sender,simulator-device-hub-input,serve-sim-endpoint-readiness}.ts (MIT, Copyright (c) 2026 Lovecast Inc.). See NOTICE.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicU64, Ordering},
        LazyLock, Mutex,
    },
    time::Duration,
};

use base64::Engine as _;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    process::Command,
    time::{sleep, timeout, Instant},
};

use super::controls;

const SERVE_SIM_VERSION: &str = "0.1.50";
const TOUCH_MESSAGE_TAG: u8 = 0x03;
#[cfg(target_os = "macos")]
const DEVICE_HUB_INPUT_KEY: &str = "com.apple.coredevice.dtuhidd.active";
#[cfg(target_os = "macos")]
const MAC_OPEN_SHIM: &str = r#"#!/bin/sh
has_simulator_target=0
for arg in "$@"; do
  case "$arg" in
    Simulator|Simulator.app|com.apple.iphonesimulator|*Simulator.app*)
      has_simulator_target=1
      ;;
  esac
done
if [ "$has_simulator_target" = "1" ]; then
  /usr/bin/open -gj -a Simulator 2>/dev/null
  exit 0
fi
exec /usr/bin/open "$@"
"#;

#[cfg(target_os = "macos")]
static INSTALLING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static ACTIVE_SESSIONS: LazyLock<Mutex<HashMap<String, (String, u64)>>> =
    LazyLock::new(Mutex::default);
static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Executable {
    Binary(PathBuf),
    NodeScript { node: PathBuf, script: PathBuf },
}

#[derive(Debug, Clone)]
pub(super) struct ServeSimSession {
    pub udid: String,
    pub stream_url: String,
    pub ws_url: String,
    pub token: u64,
}

#[cfg(target_os = "macos")]
fn install_dir() -> Option<PathBuf> {
    ::files::paths::misty_shared_dir("tools").map(|dir| dir.join("serve-sim"))
}

#[cfg(target_os = "macos")]
pub(super) fn resolve() -> Option<Executable> {
    if let Some(binary) = controls::local_tool("serve-sim") {
        return Some(Executable::Binary(binary));
    }
    let script = install_dir()?
        .join("node_modules")
        .join("serve-sim")
        .join("dist")
        .join("serve-sim.js");
    if script.is_file() {
        let node = controls::local_tool("node")?;
        return Some(Executable::NodeScript { node, script });
    }
    None
}

#[cfg(not(target_os = "macos"))]
pub(super) fn resolve() -> Option<Executable> {
    None
}

pub(super) fn is_available() -> bool {
    resolve().is_some()
}

pub(super) fn kill_args(udid: &str) -> [String; 2] {
    // `--kill [device]` takes an optional value; a separate argument kills every stream.
    [format!("--kill={udid}"), "-q".into()]
}

fn parse_node_major_version(output: &str) -> Option<u32> {
    let trimmed = output.trim().trim_start_matches('v');
    trimmed.split('.').next()?.parse::<u32>().ok()
}

fn is_loopback_host(host: Option<&str>) -> bool {
    matches!(host, Some("127.0.0.1" | "localhost" | "::1" | "[::1]"))
}

fn validate_loopback_stream_url(raw: &str) -> Result<String, String> {
    let parsed = url::Url::parse(raw).map_err(|_| "serve-sim returned an invalid stream URL.")?;
    if parsed.scheme() != "http"
        || !is_loopback_host(parsed.host_str())
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || !parsed.path().ends_with("/stream.mjpeg")
    {
        return Err("serve-sim stream URL must target local loopback /stream.mjpeg.".into());
    }
    Ok(parsed.to_string())
}

fn validate_loopback_ws_url(raw: &str) -> Result<String, String> {
    let parsed =
        url::Url::parse(raw).map_err(|_| "serve-sim returned an invalid WebSocket URL.")?;
    if parsed.scheme() != "ws"
        || !is_loopback_host(parsed.host_str())
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port_or_known_default().is_none()
    {
        return Err("serve-sim WebSocket URL must target local loopback.".into());
    }
    Ok(parsed.to_string())
}

pub(super) fn parse_detached_session(
    raw: &str,
    udid: &str,
) -> Result<(String, String, String), String> {
    let trimmed = raw.trim();
    let json_slice = trimmed
        .find('{')
        .and_then(|start| trimmed.rfind('}').map(|end| &trimmed[start..=end]))
        .ok_or("serve-sim did not return session endpoints.")?;
    let value: serde_json::Value = serde_json::from_str(json_slice)
        .map_err(|_| "serve-sim returned unreadable session JSON.")?;
    let device = value["device"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(udid)
        .to_owned();
    let raw_ws = value["wsUrl"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("serve-sim did not return a WebSocket endpoint.")?;
    let raw_stream = if let Some(s) = value["streamUrl"].as_str().filter(|s| !s.is_empty()) {
        s.to_owned()
    } else if let Some(base) = value["url"].as_str().filter(|s| !s.is_empty()) {
        if base.ends_with("/stream.mjpeg") {
            base.to_owned()
        } else {
            format!("{}/stream.mjpeg", base.trim_end_matches('/'))
        }
    } else {
        return Err("serve-sim did not return a stream endpoint.".into());
    };
    let stream_url = validate_loopback_stream_url(&raw_stream)?;
    let ws_url = validate_loopback_ws_url(raw_ws)?;
    Ok((device, stream_url, ws_url))
}

#[cfg(target_os = "macos")]
fn ensure_open_shim() -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let dir = ::files::paths::misty_shared_dir("tools")?.join("serve-sim-bin");
    if !dir.exists() {
        let _ = std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir);
    }
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    let shim = dir.join("open");
    if std::fs::symlink_metadata(&shim).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return None;
    }
    let existing = std::fs::read_to_string(&shim).unwrap_or_default();
    if existing != MAC_OPEN_SHIM {
        std::fs::write(&shim, MAC_OPEN_SHIM).ok()?;
    }
    std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).ok()?;
    Some(dir)
}

#[cfg(target_os = "macos")]
fn compose_path(extra_dirs: &[PathBuf]) -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = extra_dirs.to_vec();
    for entry in std::env::split_paths(&crate::config::support::search_path()) {
        if entry.is_absolute() && !dirs.contains(&entry) {
            dirs.push(entry);
        }
    }
    for standard in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
        let p = PathBuf::from(standard);
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

fn concise_failure(stdout: &str, stderr: &str) -> String {
    let combined = if !stderr.trim().is_empty() {
        stderr.trim()
    } else {
        stdout.trim()
    };
    let line = combined
        .lines()
        .find(|l| l.contains("Error:"))
        .or_else(|| combined.lines().find(|l| !l.trim().is_empty()))
        .unwrap_or("serve-sim command failed.");
    line.trim().chars().take(240).collect()
}

#[cfg(target_os = "macos")]
async fn run_command_bounded(
    mut command: Command,
    limit: Duration,
    stdout_cap: u64,
    stderr_cap: u64,
) -> Result<(String, String, bool), String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|err| format!("Could not start process: {err}"))?;
    timeout(limit, async {
        let mut out_reader = child
            .stdout
            .take()
            .ok_or("Missing stdout.")?
            .take(stdout_cap + 1);
        let mut err_reader = child
            .stderr
            .take()
            .ok_or("Missing stderr.")?
            .take(stderr_cap);
        let mut out_bytes = Vec::new();
        let mut err_bytes = Vec::new();
        let (out_res, err_res) = tokio::join!(
            out_reader.read_to_end(&mut out_bytes),
            err_reader.read_to_end(&mut err_bytes),
        );
        out_res.map_err(|err| format!("Failed to read command output: {err}"))?;
        let _ = err_res;
        if out_bytes.len() as u64 > stdout_cap {
            return Err("Command output exceeded limit.".into());
        }
        let status = child
            .wait()
            .await
            .map_err(|err| format!("Failed waiting for process: {err}"))?;
        Ok((
            String::from_utf8_lossy(&out_bytes).into_owned(),
            String::from_utf8_lossy(&err_bytes).into_owned(),
            status.success(),
        ))
    })
    .await
    .map_err(|_| "The simulator helper timed out.".to_owned())?
}

#[cfg(target_os = "macos")]
pub(super) async fn run(args: &[&str], limit: Duration) -> Result<String, String> {
    let exec = resolve().ok_or("serve-sim is not installed.")?;
    let mut extra_paths = Vec::new();
    if let Some(shim) = ensure_open_shim() {
        extra_paths.push(shim);
    }
    let mut cmd = match &exec {
        Executable::Binary(bin) => {
            let mut c = Command::new(bin);
            if let Some(parent) = bin.parent() {
                c.current_dir(parent);
                extra_paths.push(parent.to_path_buf());
            }
            c
        }
        Executable::NodeScript { node, script } => {
            let mut c = Command::new(node);
            c.arg(script);
            if let Some(parent) = node.parent() {
                extra_paths.push(parent.to_path_buf());
            }
            if let Some(parent) = script.parent() {
                c.current_dir(parent);
            }
            c
        }
    };
    cmd.args(args)
        .env("PATH", compose_path(&extra_paths))
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH");
    let (stdout, stderr, ok) = run_command_bounded(cmd, limit, 8 * 1024 * 1024, 64 * 1024).await?;
    if !ok {
        return Err(concise_failure(&stdout, &stderr));
    }
    Ok(stdout)
}

#[cfg(target_os = "macos")]
async fn wait_for_tcp_ready(stream_url: &str, limit: Duration) -> bool {
    let Ok(parsed) = url::Url::parse(stream_url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let Some(port) = parsed.port_or_known_default() else {
        return false;
    };
    let addr = format!("{host}:{port}");
    let deadline = Instant::now() + limit;
    while Instant::now() <= deadline {
        if timeout(Duration::from_millis(500), TcpStream::connect(&addr))
            .await
            .is_ok_and(|res| res.is_ok())
        {
            return true;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        sleep(remaining.min(Duration::from_millis(100))).await;
    }
    false
}

#[cfg(target_os = "macos")]
pub(super) async fn start_session(udid: &str) -> Result<ServeSimSession, String> {
    if !controls::ios_id(udid) {
        return Err("Select a running local iOS simulator.".into());
    }
    let output = match run(&["--detach", "-q", udid], Duration::from_secs(30)).await {
        Ok(out) => out,
        Err(err)
            if err
                .to_ascii_lowercase()
                .contains("no framebuffer display descriptor found") =>
        {
            let _ = controls::invoke(Path::new("/usr/bin/xcrun"), &["simctl", "shutdown", udid])
                .await;
            let _ =
                controls::invoke(Path::new("/usr/bin/xcrun"), &["simctl", "boot", udid]).await;
            run(&["--detach", "-q", udid], Duration::from_secs(30)).await?
        }
        Err(err) => return Err(err),
    };
    let (device, stream_url, ws_url) = parse_detached_session(&output, udid)?;
    if !wait_for_tcp_ready(&stream_url, Duration::from_secs(5)).await {
        stop_session(&device).await;
        return Err("serve-sim started, but its local stream endpoint did not respond.".into());
    }
    let token = SESSION_SEQ.fetch_add(1, Ordering::AcqRel);
    if let Ok(mut map) = ACTIVE_SESSIONS.lock() {
        map.insert(device.clone(), (ws_url.clone(), token));
    }
    Ok(ServeSimSession {
        udid: device,
        stream_url,
        ws_url,
        token,
    })
}

pub(super) fn unregister_session(udid: &str, token: u64) {
    if let Ok(mut map) = ACTIVE_SESSIONS.lock() {
        if map.get(udid).is_some_and(|(_, current)| *current == token) {
            map.remove(udid);
        }
    }
}

#[cfg(target_os = "macos")]
pub(super) async fn stop_session(udid: &str) {
    if !controls::ios_id(udid) {
        return;
    }
    let args = kill_args(udid);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let _ = run(&arg_refs, Duration::from_secs(10)).await;

    let state_path = std::env::temp_dir()
        .join("serve-sim")
        .join(format!("server-{udid}.json"));
    if let Ok(raw) = tokio::fs::read_to_string(&state_path).await {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(pid) = val["pid"].as_i64().filter(|p| *p > 1 && *p <= i32::MAX as i64) {
                let mut ps = Command::new("/bin/ps");
                ps.args(["-p", &pid.to_string(), "-o", "command="]);
                if let Ok((out, _, true)) =
                    run_command_bounded(ps, Duration::from_secs(3), 16 * 1024, 4 * 1024).await
                {
                    if out.contains("serve-sim") && out.contains(udid) {
                        // SAFETY: pid verified to belong to a serve-sim helper for this UDID.
                        unsafe {
                            libc::kill(pid as libc::pid_t, libc::SIGTERM);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub(super) async fn assert_not_shadowed_by_device_hub(udid: &str) -> Result<(), String> {
    let mut cmd = Command::new("/usr/bin/xcrun");
    cmd.args(["simctl", "spawn", udid, "notifyutil", "-g", DEVICE_HUB_INPUT_KEY]);
    if let Ok((stdout, _, true)) =
        run_command_bounded(cmd, Duration::from_secs(5), 16 * 1024, 4 * 1024).await
    {
        if stdout.trim() == format!("{DEVICE_HUB_INPUT_KEY} 1") {
            return Err(
                "Xcode Device Hub is capturing simulator input. Close Device Hub and try again."
                    .into(),
            );
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) async fn tap(udid: &str, x: i32, y: i32) -> Result<String, String> {
    if !controls::ios_id(udid) {
        return Err("Select a running local iOS simulator.".into());
    }
    assert_not_shadowed_by_device_hub(udid).await?;
    let xs = x.to_string();
    let ys = y.to_string();
    run(&["tap", &xs, &ys, "-d", udid], Duration::from_secs(12)).await?;
    Ok(format!("Tapped ({x}, {y})"))
}

pub(super) fn encode_touch_frame(kind: &str, x: f64, y: f64) -> Vec<u8> {
    let json = serde_json::json!({ "type": kind, "x": x, "y": y }).to_string();
    let mut frame = Vec::with_capacity(1 + json.len());
    frame.push(TOUCH_MESSAGE_TAG);
    frame.extend_from_slice(json.as_bytes());
    frame
}

fn build_masked_ws_frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | (opcode & 0x0f));
    let len = payload.len();
    if len < 126 {
        out.push(0x80 | (len as u8));
    } else if len <= u16::MAX as usize {
        out.push(0x80 | 126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0x80 | 127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(&mask);
    for (idx, byte) in payload.iter().enumerate() {
        out.push(byte ^ mask[idx & 3]);
    }
    out
}

#[cfg(target_os = "macos")]
async fn send_ws_frames(ws_url: &str, frames: &[Vec<u8>]) -> Result<(), String> {
    let parsed = url::Url::parse(ws_url).map_err(|_| "Invalid simulator input URL.")?;
    if parsed.scheme() != "ws" || !is_loopback_host(parsed.host_str()) {
        return Err("Simulator input URL must target local loopback.".into());
    }
    let host = parsed.host_str().ok_or("Missing simulator input host.")?;
    let port = parsed
        .port_or_known_default()
        .ok_or("Missing simulator input port.")?;
    let path_and_query = match parsed.query() {
        Some(q) => format!("{}?{q}", parsed.path()),
        None => parsed.path().to_owned(),
    };
    let mut stream = timeout(
        Duration::from_secs(5),
        TcpStream::connect(format!("{host}:{port}")),
    )
    .await
    .map_err(|_| "Simulator input stream did not open in time.")?
    .map_err(|err| format!("Could not connect to simulator input stream: {err}"))?;

    let nonce = base64::engine::general_purpose::STANDARD.encode(uuid::Uuid::new_v4().as_bytes());
    let req = format!(
        "GET {path_and_query} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {nonce}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    timeout(Duration::from_secs(5), async {
        stream
            .write_all(req.as_bytes())
            .await
            .map_err(|err| format!("Failed to open simulator input stream: {err}"))?;
        let mut header_buf = Vec::with_capacity(512);
        let mut chunk = [0u8; 256];
        loop {
            let read = stream
                .read(&mut chunk)
                .await
                .map_err(|err| format!("Simulator input handshake failed: {err}"))?;
            if read == 0 {
                return Err("Simulator input stream closed during handshake.".into());
            }
            header_buf.extend_from_slice(&chunk[..read]);
            if header_buf.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
            if header_buf.len() > 8192 {
                return Err("Simulator input handshake response was too large.".into());
            }
        }
        let response = String::from_utf8_lossy(&header_buf);
        let lower = response.to_ascii_lowercase();
        if !response.starts_with("HTTP/1.1 101")
            || !lower.contains("upgrade: websocket")
            || !lower.contains("connection: upgrade")
        {
            return Err("Simulator input stream rejected WebSocket upgrade.".into());
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|_| "Simulator input handshake timed out.".to_owned())??;

    for (idx, payload) in frames.iter().enumerate() {
        let uuid_bytes = uuid::Uuid::new_v4().into_bytes();
        let mask = [uuid_bytes[0], uuid_bytes[1], uuid_bytes[2], uuid_bytes[3]];
        let wire = build_masked_ws_frame(0x02, payload, mask);
        stream
            .write_all(&wire)
            .await
            .map_err(|err| format!("Failed to send simulator gesture: {err}"))?;
        if idx + 1 < frames.len() {
            sleep(Duration::from_millis(16)).await;
        }
    }
    sleep(Duration::from_millis(50)).await;
    let close_bytes = uuid::Uuid::new_v4().into_bytes();
    let close_mask = [
        close_bytes[0],
        close_bytes[1],
        close_bytes[2],
        close_bytes[3],
    ];
    let _ = stream
        .write_all(&build_masked_ws_frame(0x08, &[], close_mask))
        .await;
    let _ = stream.shutdown().await;
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) async fn swipe(
    udid: &str,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    duration_ms: i32,
) -> Result<String, String> {
    if !controls::ios_id(udid) {
        return Err("Select a running local iOS simulator.".into());
    }
    let ws_url = ACTIVE_SESSIONS
        .lock()
        .ok()
        .and_then(|map| map.get(udid).map(|(url, _)| url.clone()))
        .ok_or("Start the simulator preview before swiping with serve-sim.")?;
    assert_not_shadowed_by_device_hub(udid).await?;
    let steps = ((duration_ms as f64) / 16.0).round().clamp(2.0, 120.0) as usize;
    let mut frames = Vec::with_capacity(steps + 1);
    frames.push(encode_touch_frame("begin", f64::from(x1), f64::from(y1)));
    for step in 1..steps {
        let t = (step as f64) / (steps as f64);
        let x = f64::from(x1) + (f64::from(x2 - x1) * t);
        let y = f64::from(y1) + (f64::from(y2 - y1) * t);
        frames.push(encode_touch_frame("move", x, y));
    }
    frames.push(encode_touch_frame("end", f64::from(x2), f64::from(y2)));
    send_ws_frames(&ws_url, &frames).await?;
    Ok(format!("Swiped ({x1},{y1}) -> ({x2},{y2})"))
}

pub(super) struct MjpegAccumulator {
    pending: Vec<u8>,
    max_pending_bytes: usize,
}

impl MjpegAccumulator {
    pub(super) fn new(max_pending_bytes: usize) -> Self {
        Self {
            pending: Vec::new(),
            max_pending_bytes: max_pending_bytes.max(4),
        }
    }

    pub(super) fn push(&mut self, chunk: &[u8]) -> Vec<Vec<u8>> {
        if chunk.is_empty() {
            return Vec::new();
        }
        let mut cursor = if self.pending.is_empty() {
            chunk.to_vec()
        } else {
            let mut combined = Vec::with_capacity(self.pending.len() + chunk.len());
            combined.extend_from_slice(&self.pending);
            combined.extend_from_slice(chunk);
            self.pending.clear();
            combined
        };
        let mut frames = Vec::new();
        let mut offset = 0usize;
        while offset < cursor.len() {
            let slice = &cursor[offset..];
            let Some(rel_start) = slice.windows(2).position(|w| w == [0xff, 0xd8]) else {
                if slice.last() == Some(&0xff) {
                    self.pending.push(0xff);
                }
                return frames;
            };
            offset += rel_start;
            let frame_slice = &cursor[offset..];
            let Some(rel_end) = frame_slice[2..].windows(2).position(|w| w == [0xff, 0xd9]) else {
                let tail = if frame_slice.len() > self.max_pending_bytes {
                    &frame_slice[frame_slice.len() - self.max_pending_bytes..]
                } else {
                    frame_slice
                };
                self.pending.extend_from_slice(tail);
                return frames;
            };
            let end = offset + 2 + rel_end + 2;
            frames.push(cursor[offset..end].to_vec());
            offset = end;
        }
        cursor.clear();
        frames
    }
}

#[cfg(target_os = "macos")]
async fn install_serve_sim() -> Result<String, String> {
    let _guard = INSTALLING
        .try_lock()
        .map_err(|_| "serve-sim installation is already in progress.".to_owned())?;
    let node = controls::local_tool("node")
        .ok_or("Install Node.js 20 or newer (with npm) to install serve-sim.")?;
    let npm = controls::local_tool("npm")
        .ok_or("Install Node.js 20 or newer (with npm) to install serve-sim.")?;

    let mut version_cmd = Command::new(&node);
    version_cmd
        .arg("-v")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH");
    let (ver_out, _, ver_ok) =
        run_command_bounded(version_cmd, Duration::from_secs(5), 4 * 1024, 4 * 1024).await?;
    if !ver_ok || parse_node_major_version(&ver_out).is_none_or(|major| major < 20) {
        return Err("serve-sim requires Node.js 20 or newer.".into());
    }

    let prefix = install_dir().ok_or("Could not resolve Misty tools directory.")?;
    tokio::fs::create_dir_all(&prefix)
        .await
        .map_err(|err| format!("Could not prepare tools folder: {err}"))?;
    let prefix_str = prefix
        .to_str()
        .ok_or("Invalid Misty tools directory path.")?;
    let spec = format!("serve-sim@{SERVE_SIM_VERSION}");

    let mut extra_paths = Vec::new();
    if let Some(parent) = node.parent() {
        extra_paths.push(parent.to_path_buf());
    }
    let mut env = crate::config::support::child_env();
    env.insert(
        "PATH".to_owned(),
        compose_path(&extra_paths).to_string_lossy().into_owned(),
    );

    let mut npm_cmd = Command::new(&npm);
    npm_cmd
        .args([
            "install",
            "--prefix",
            prefix_str,
            "--no-audit",
            "--no-fund",
            &spec,
        ])
        .current_dir(&prefix)
        .envs(env)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH");
    let (stdout, stderr, ok) =
        run_command_bounded(npm_cmd, Duration::from_secs(180), 512 * 1024, 128 * 1024).await?;
    if !ok {
        return Err(format!(
            "Failed to install serve-sim: {}",
            concise_failure(&stdout, &stderr)
        ));
    }
    let entry = prefix
        .join("node_modules")
        .join("serve-sim")
        .join("dist")
        .join("serve-sim.js");
    if !entry.is_file() {
        return Err("serve-sim finished installing, but its entrypoint was not found.".into());
    }
    Ok(format!("serve-sim {SERVE_SIM_VERSION} installed."))
}

#[tauri::command]
pub async fn devices_install_serve_sim(webview: tauri::Webview) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Install serve-sim from a desktop window.".into());
    }
    #[cfg(target_os = "macos")]
    {
        install_serve_sim().await
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("serve-sim is only available on macOS.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UDID: &str = "11111111-2222-4333-8444-555555555555";

    #[test]
    fn parses_node_major_versions() {
        assert_eq!(parse_node_major_version("v26.3.1\n"), Some(26));
        assert_eq!(parse_node_major_version("20.0.0"), Some(20));
        assert_eq!(parse_node_major_version("v18.19.0"), Some(18));
        assert_eq!(parse_node_major_version("not-a-version"), None);
    }

    #[test]
    fn parses_detached_session_and_enforces_loopback() {
        let direct = r#"{"device":"11111111-2222-4333-8444-555555555555","streamUrl":"http://127.0.0.1:4555/stream.mjpeg","wsUrl":"ws://127.0.0.1:4555/ws"}"#;
        let (dev, stream, ws) = parse_detached_session(direct, UDID).unwrap();
        assert_eq!(dev, UDID);
        assert_eq!(stream, "http://127.0.0.1:4555/stream.mjpeg");
        assert_eq!(ws, "ws://127.0.0.1:4555/ws");

        let from_url = r#"{"url":"http://localhost:4555/","wsUrl":"ws://localhost:4555/input"}"#;
        let (dev, stream, ws) = parse_detached_session(from_url, UDID).unwrap();
        assert_eq!(dev, UDID);
        assert_eq!(stream, "http://localhost:4555/stream.mjpeg");
        assert_eq!(ws, "ws://localhost:4555/input");

        for bad in [
            r#"{"streamUrl":"http://example.com:4555/stream.mjpeg","wsUrl":"ws://127.0.0.1:4555"}"#,
            r#"{"streamUrl":"https://127.0.0.1:4555/stream.mjpeg","wsUrl":"ws://127.0.0.1:4555"}"#,
            r#"{"streamUrl":"http://127.0.0.1:4555/stream.mjpeg","wsUrl":"wss://127.0.0.1:4555"}"#,
            r#"{"streamUrl":"http://user:pass@127.0.0.1:4555/stream.mjpeg","wsUrl":"ws://127.0.0.1:4555"}"#,
            r#"{"streamUrl":"http://127.0.0.1:4555/other","wsUrl":"ws://127.0.0.1:4555"}"#,
        ] {
            assert!(parse_detached_session(bad, UDID).is_err(), "{bad}");
        }
    }

    #[test]
    fn kill_args_keep_udid_attached_to_flag() {
        assert_eq!(kill_args(UDID), [format!("--kill={UDID}"), "-q".into()]);
    }

    #[test]
    fn encodes_touch_frame_and_masked_ws_binary_frames() {
        let frame = encode_touch_frame("begin", 10.5, 20.0);
        assert_eq!(frame[0], 0x03);
        let parsed: serde_json::Value = serde_json::from_slice(&frame[1..]).unwrap();
        assert_eq!(parsed["type"], "begin");
        assert_eq!(parsed["x"], 10.5);
        assert_eq!(parsed["y"], 20.0);

        let mask = [0x11, 0x22, 0x33, 0x44];
        for size in [12usize, 200usize] {
            let payload = vec![0x5au8; size];
            let wire = build_masked_ws_frame(0x02, &payload, mask);
            assert_eq!(wire[0], 0x82);
            assert_ne!(wire[1] & 0x80, 0);
            let header_len = if size < 126 { 6 } else { 8 };
            assert_eq!(wire.len(), header_len + size);
            let unmasked: Vec<u8> = wire[header_len..]
                .iter()
                .enumerate()
                .map(|(i, b)| b ^ mask[i & 3])
                .collect();
            assert_eq!(unmasked, payload);
        }
    }

    #[test]
    fn mjpeg_accumulator_handles_split_markers_multi_frames_and_bounds() {
        let mut acc = MjpegAccumulator::new(16);
        assert!(acc.push(&[0x00, 0x01, 0xff]).is_empty());
        assert!(acc.push(&[0xd8, 0xaa, 0xbb, 0xff]).is_empty());
        let first = acc.push(&[0xd9, 0xff, 0xd8, 0x11, 0xff, 0xd9]);
        assert_eq!(
            first,
            vec![
                vec![0xff, 0xd8, 0xaa, 0xbb, 0xff, 0xd9],
                vec![0xff, 0xd8, 0x11, 0xff, 0xd9],
            ]
        );
        // Oversized unterminated frame trims pending to max_pending_bytes.
        let mut bounded = MjpegAccumulator::new(8);
        assert!(bounded.push(&[0xff, 0xd8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]).is_empty());
        assert_eq!(bounded.pending.len(), 8);
    }
}
