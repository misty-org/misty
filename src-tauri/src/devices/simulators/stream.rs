// Based on Orca's android/{android-stream-controller,scrcpy-stream-session}.ts
// (MIT © 2026 Lovecast Inc. See NOTICE). The emulator's screenrecord provides
// Annex B on stdout without installing a server, forwarding ports or writing files.
#[cfg(any(target_os = "macos", test))]
mod ios;

use super::controls::{android_id, command, invoke, local_tool};
use base64::Engine as _;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    sync::{mpsc, oneshot},
    time::timeout,
};

const STOPPED: &str = "The emulator preview stopped. Refresh simulators and try again.";
const LIMIT: usize = 64 * 1024;
type Reply = oneshot::Sender<Vec<u8>>;
type Requests = mpsc::Receiver<Reply>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    device: String,
    transport: Option<u32>,
    stream: String,
}

impl Target {
    fn valid(&self) -> bool {
        let supported = match self.transport {
            Some(transport) => transport > 0 && android_id(&self.device),
            None => cfg!(target_os = "macos") && super::controls::ios_id(&self.device),
        };
        supported
            && self.stream.len() == 36
            && uuid::Uuid::parse_str(&self.stream)
                .is_ok_and(|id| id.get_version_num() == 4 && id.to_string() == self.stream)
    }
}

struct Stream {
    target: Target,
    reads: mpsc::Sender<Reply>,
    // Dropping the owner cancels even a blocked read or a startup probe.
    _stop: oneshot::Sender<()>,
}

type Windows = HashMap<String, Stream>;
static STREAMS: LazyLock<Mutex<Windows>> = LazyLock::new(Mutex::default);

pub(crate) fn close_window(window: &str) {
    if let Ok(mut streams) = STREAMS.lock() {
        streams.remove(window);
    }
}

pub(super) async fn verify_serial(tool: &Path, id: &str, transport: u32) -> Result<String, String> {
    if !android_id(id) || transport == 0 {
        return Err(STOPPED.into());
    }
    let key = transport.to_string();
    let serial = invoke(tool, &["-t", &key, "get-serialno"]).await?;
    if serial.trim_ascii() != id.as_bytes() {
        return Err(STOPPED.into());
    }
    Ok(key)
}

async fn verified(id: &str, transport: u32) -> Result<(PathBuf, String), String> {
    let tool = local_tool("adb").ok_or(STOPPED)?;
    let key = verify_serial(&tool, id, transport).await?;
    let virtual_device = invoke(&tool, &["-t", &key, "shell", "getprop", "ro.kernel.qemu"]).await?;
    if virtual_device.trim_ascii() != b"1" {
        return Err(STOPPED.into());
    }
    Ok((tool, key))
}

// Keep the still fallback and gestures on the exact transport from discovery,
// even if another emulator starts on the old serial in the meantime.
pub(super) async fn pinned_action(
    id: &str,
    transport: u32,
    action: &str,
    value: Option<&str>,
) -> Result<String, String> {
    let (tool, key) = verified(id, transport).await?;
    if action == "live_screenshot" {
        let bytes = invoke(&tool, &["-t", &key, "exec-out", "screencap", "-p"]).await?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(STOPPED.into());
        }
        let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
        return Ok(format!("data:image/png;base64,{encoded}"));
    }
    let mut coords = match action {
        "tap" => super::parse_coords(value, 2)?,
        "swipe" => super::parse_coords(value, 4)?,
        _ => return Err(STOPPED.into()),
    };
    if action == "swipe" {
        coords.resize(5, 250);
        coords[4] = coords[4].clamp(50, 5000);
    }
    let args: Vec<_> = coords.iter().map(i32::to_string).collect();
    let mut words = vec!["-t", &key, "shell", "input", action];
    words.extend(args.iter().map(String::as_str));
    let result = invoke(&tool, &words).await?;
    if !result.trim_ascii().is_empty() {
        return Err(STOPPED.into());
    }
    Ok("ok".into())
}

fn dimensions(output: &[u8]) -> Option<[u8; 8]> {
    let text = std::str::from_utf8(output).ok()?;
    let size = text.lines().rev().find_map(|line| {
        line.strip_prefix("Override size: ")
            .or_else(|| line.strip_prefix("Physical size: "))
    })?;
    let (width, height) = size.trim().split_once('x')?;
    let (w, h) = (width.parse::<u32>().ok()?, height.parse::<u32>().ok()?);
    if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) || w * h > 8_388_608 {
        return None;
    }
    let mut bytes = [0; 8];
    bytes[..4].copy_from_slice(&w.to_be_bytes());
    bytes[4..].copy_from_slice(&h.to_be_bytes());
    Some(bytes)
}

async fn pump(mut source: impl AsyncRead + Unpin, mut requests: Requests) -> Option<()> {
    // No push queue. Pulling the next binary chunk acknowledges the previous
    // one. A vanished viewer releases the lease even on a static display.
    let mut remaining = 96 * 1024 * 1024;
    let mut chunk = vec![0; LIMIT];
    while let Some(reply) = timeout(Duration::from_secs(3), requests.recv())
        .await
        .ok()?
    {
        let count = match timeout(Duration::from_secs(2), source.read(&mut chunk)).await {
            Ok(result) => result.ok()?,
            // No frame is produced while Android is idle. An empty binary
            // reply keeps the viewer responsive. EOF still ends the stream.
            Err(_) => {
                reply.send(Vec::new()).ok()?;
                continue;
            }
        };
        if count == 0 || count > remaining || reply.send(chunk[..count].to_vec()).is_err() {
            break;
        }
        remaining -= count;
    }
    Some(())
}

async fn record(target: &Target, mut requests: Requests) -> Option<()> {
    #[cfg(target_os = "macos")]
    if target.transport.is_none() {
        return ios::record(&target.device, requests).await;
    }
    let first = requests.recv().await?;
    let (tool, key) = verified(&target.device, target.transport?).await.ok()?;
    let size = invoke(&tool, &["-t", &key, "shell", "wm", "size"])
        .await
        .ok()?;
    let header = dimensions(&size)?;
    if first.is_closed() {
        return None;
    }
    let mut child = command(
        &tool,
        &[
            "-t",
            &key,
            "exec-out",
            "screenrecord",
            "--output-format=h264",
            "--bit-rate",
            "4000000",
            "--time-limit",
            "120",
            "-",
        ],
    )
    .ok()?
    .stdout(Stdio::piped())
    .spawn()
    .ok()?;
    first.send(header.to_vec()).ok()?;
    // command() sets kill_on_drop, including when stop wins the select.
    pump(child.stdout.take()?, requests).await
}

fn request(
    windows: &mut Windows,
    window: &str,
    target: &Target,
    reply: Reply,
) -> Result<(), String> {
    let stream = windows
        .get(window)
        .filter(|stream| stream.target == *target)
        .ok_or(STOPPED)?;
    stream.reads.try_send(reply).map_err(|_| STOPPED.into())
}

fn open(windows: &mut Windows, window: String, target: Target) -> Result<(), String> {
    if !target.valid() || windows.contains_key(&window) || windows.len() >= 4 {
        return Err(STOPPED.into());
    }
    let (reads, requests) = mpsc::channel(1);
    let (stop, stopped) = oneshot::channel();
    windows.insert(
        window.clone(),
        Stream {
            target: target.clone(),
            reads: reads.clone(),
            _stop: stop,
        },
    );
    tokio::spawn(async move {
        tokio::select! {
            biased;
            _ = stopped => (),
            _ = async {
                if target.transport.is_some() {
                    let _ = timeout(Duration::from_secs(125), record(&target, requests)).await;
                } else {
                    let _ = record(&target, requests).await;
                }
            } => (),
        }
        if let Ok(mut windows) = STREAMS.lock() {
            if windows
                .get(&window)
                .is_some_and(|s| s.reads.same_channel(&reads))
            {
                windows.remove(&window);
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn devices_simulator_stream(
    webview: tauri::Webview,
    device_id: String,
    transport_id: Option<u32>,
    stream_id: String,
    start: bool,
) -> Result<tauri::ipc::Response, String> {
    let label = webview.label();
    if !crate::browser::app_windows::is_person_window(label) {
        return Err(STOPPED.into());
    }
    let target = Target {
        device: device_id,
        transport: transport_id,
        stream: stream_id,
    };
    let (reply, result) = oneshot::channel();
    {
        let mut windows = STREAMS.lock().map_err(|_| STOPPED)?;
        if start {
            open(&mut windows, label.into(), target.clone())?;
        }
        request(&mut windows, label, &target, reply)?;
    }
    result
        .await
        .map(tauri::ipc::Response::new)
        .map_err(|_| STOPPED.into())
}

#[tauri::command]
pub fn devices_simulator_stream_stop(webview: tauri::Webview, stream_id: String) {
    let window = webview.label();
    if let Ok(mut windows) = STREAMS.lock() {
        if windows
            .get(window)
            .is_some_and(|stream| stream.target.stream == stream_id)
        {
            windows.remove(window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Target {
        Target {
            device: "emulator-5554".to_owned(),
            transport: Some(42),
            stream: uuid::Uuid::new_v4().to_string(),
        }
    }

    #[test]
    fn only_running_emulators_get_stream_transport_ids() {
        let inventory = super::super::android_devices(
            "List of devices attached\nemulator-5554 device model:Test transport_id:42\nserial device transport_id:64\nemulator-5558 offline transport_id:45\nemulator-5556 device transport_id:0\nemulator-usb device transport_id:10\n"
        );
        assert_eq!(
            inventory
                .iter()
                .map(|row| row.transport_id)
                .collect::<Vec<_>>(),
            vec![Some(42), None, None, None, None]
        );
        assert!(target().valid());
        assert!(!Target {
            transport: Some(0),
            ..target()
        }
        .valid());
        assert!(!Target {
            device: "192.0.2.1:5555".to_owned(),
            ..target()
        }
        .valid());
        assert!(!Target {
            stream: "invalid".to_owned(),
            ..target()
        }
        .valid());
    }

    #[test]
    fn previews_are_bound_to_current_window_transport_and_viewer() {
        let target = target();
        let (stop, mut cancelled) = oneshot::channel();
        let (reads, _requests) = mpsc::channel(1);
        let mut windows = Windows::new();
        windows.insert(
            "owner".into(),
            Stream {
                target: target.clone(),
                reads,
                _stop: stop,
            },
        );
        let read = || oneshot::channel().0;
        assert!(request(&mut windows, "other", &target, read()).is_err());
        assert!(request(
            &mut windows,
            "owner",
            &Target {
                transport: Some(44),
                ..target.clone()
            },
            read()
        )
        .is_err());
        assert!(request(
            &mut windows,
            "owner",
            &Target {
                stream: "old".to_owned(),
                ..target.clone()
            },
            read()
        )
        .is_err());
        assert!(request(&mut windows, "owner", &target, read()).is_ok());
        assert!(request(&mut windows, "owner", &target, read()).is_err());
        windows.remove("owner");
        assert_eq!(
            cancelled.try_recv(),
            Err(oneshot::error::TryRecvError::Closed)
        );
    }

    #[test]
    fn preview_rejects_unknown_or_excessive_device_geometry() {
        let header = dimensions(b"Physical size: 2048x4096\nOverride size: 1080x1920\n").unwrap();
        assert_eq!(header, [0, 0, 4, 56, 0, 0, 7, 128]);
        for size in [
            "",
            "Physical size: 0x1080",
            "Physical size: 4096x4096",
            "Physical size: 1x4097",
        ] {
            assert!(dimensions(size.as_bytes()).is_none());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn idle_display_resumes_without_relaunch_and_stops_after_losing_viewer() {
        use tokio::io::AsyncWriteExt;
        let (reads, requests) = mpsc::channel(1);
        let (mut writer, reader) = tokio::io::duplex(4);
        let worker = tokio::spawn(pump(reader, requests));
        let (reply, response) = oneshot::channel();
        reads.send(reply).await.unwrap();
        assert_eq!(response.await.unwrap(), Vec::<u8>::new());
        writer.write_all(&[1, 2, 3, 4]).await.unwrap();
        let (reply, response) = oneshot::channel();
        reads.send(reply).await.unwrap();
        assert_eq!(response.await.unwrap(), vec![1, 2, 3, 4]);
        // The channel is still open, but the viewer stopped asking for data.
        tokio::time::advance(Duration::from_secs(4)).await;
        assert_eq!(worker.await.unwrap(), None);
        assert!(reads.is_closed());
    }

    #[tokio::test]
    async fn binary_preview_delivers_bounded_bytes_until_eof_or_disconnect() {
        let (reads, requests) = mpsc::channel(1);
        let source = vec![13u8; LIMIT + 20];
        let worker = tokio::spawn(async move { pump(source.as_slice(), requests).await });
        for size in [LIMIT, 20] {
            let (reply, response) = oneshot::channel();
            reads.send(reply).await.unwrap();
            assert_eq!(response.await.unwrap(), vec![13; size]);
        }
        let (reply, response) = oneshot::channel();
        reads.send(reply).await.unwrap();
        assert!(response.await.is_err());
        worker.await.unwrap();
        let (reads, requests) = mpsc::channel(1);
        drop(reads);
        let (_writer, reader) = tokio::io::duplex(4);
        assert_eq!(pump(reader, requests).await, Some(()));
    }
}
