// Orca's iOS backend and use-emulator-frame-stream.ts deliver one JPEG per
// frame. When serve-sim is available, Misty streams its MJPEG feed directly
// with no 2-minute cutoff; otherwise Misty asks CoreSimulator directly and
// writes each frame into a private temporary directory removed on drop, since
// `simctl io screenshot` treats `-` as a literal filename on macOS/Xcode.
use super::Requests;
use crate::devices::simulators::{controls, serve_sim};
#[cfg(target_os = "macos")]
use futures_util::StreamExt;
use std::{future::Future, io::Cursor, time::Duration};
use tokio::sync::watch;
use tokio::time::{sleep_until, timeout, Instant};

const FRAME_LIMIT: usize = 4 * 1024 * 1024;
const RATE: Duration = Duration::from_millis(200);
const SERVE_SIM_MIN_INTERVAL: Duration = Duration::from_millis(33);
const START: &[u8] = b"ios-jpg1";

fn args<'a>(id: &'a str, out: &'a str) -> Option<[&'a str; 7]> {
    (controls::ios_id(id) && !out.is_empty() && !out.starts_with('-')).then_some([
        "simctl",
        "io",
        id,
        "screenshot",
        "--type=jpeg",
        "--display=internal",
        out,
    ])
}

#[cfg(target_os = "macos")]
struct TempDir(std::path::PathBuf);

#[cfg(target_os = "macos")]
impl TempDir {
    fn new() -> std::io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        let path = std::env::temp_dir().join(format!(
            "misty-sim-stream-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
}

#[cfg(target_os = "macos")]
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(target_os = "macos")]
struct FileGuard(std::path::PathBuf);

#[cfg(target_os = "macos")]
impl Drop for FileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(target_os = "macos")]
async fn capture_frame(
    tool: &std::path::Path,
    id: &str,
    dir: &std::path::Path,
    seq: u64,
) -> Result<Vec<u8>, String> {
    use tokio::io::AsyncReadExt;
    let path = dir.join(format!("frame-{seq}.jpg"));
    let out = path.to_str().ok_or("Invalid frame path.")?;
    let words = args(id, out).ok_or("Invalid simulator target.")?;
    let _guard = FileGuard(path.clone());
    controls::invoke(tool, &words).await?;
    let file = tokio::fs::File::open(&path)
        .await
        .map_err(|err| format!("Failed to read simulator frame: {err}"))?;
    let mut bytes = Vec::new();
    file.take((FRAME_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .await
        .map_err(|err| format!("Failed to read simulator frame: {err}"))?;
    if bytes.len() > FRAME_LIMIT {
        return Err("Frame exceeded limit.".into());
    }
    Ok(bytes)
}

fn packet(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() > FRAME_LIMIT
        || !bytes.starts_with(&[0xff, 0xd8])
        || !bytes.ends_with(&[0xff, 0xd9])
    {
        return None;
    }
    let (w, h) = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Jpeg)
        .into_dimensions()
        .ok()?;
    if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) || w * h > 8_388_608 {
        return None;
    }
    let mut packet = Vec::with_capacity(bytes.len() + 8);
    packet.extend_from_slice(&w.to_be_bytes());
    packet.extend_from_slice(&h.to_be_bytes());
    packet.extend_from_slice(bytes);
    Some(packet)
}

async fn pump<F, Fut>(mut requests: Requests, mut read: F) -> Option<()>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Vec<u8>, String>>,
{
    let mut next = Instant::now();
    let mut remaining = 256 * 1024 * 1024;
    let end = next + Duration::from_secs(120);
    while let Some(reply) = timeout(Duration::from_secs(3), requests.recv())
        .await
        .ok()?
    {
        sleep_until(next).await;
        if reply.is_closed() || Instant::now() >= end {
            break;
        }
        next = Instant::now() + RATE;
        let bytes = timeout(Duration::from_secs(5), read()).await.ok()?.ok()?;
        if bytes.len() > remaining {
            break;
        }
        remaining -= bytes.len();
        reply.send(packet(&bytes)?).ok()?;
    }
    Some(())
}

#[cfg(target_os = "macos")]
struct SessionGuard {
    udid: String,
    token: u64,
}

#[cfg(target_os = "macos")]
impl Drop for SessionGuard {
    fn drop(&mut self) {
        serve_sim::unregister_session(&self.udid, self.token);
        let udid = self.udid.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                serve_sim::stop_session(&udid).await;
            });
        }
    }
}

#[cfg(target_os = "macos")]
struct AbortOnDrop(tokio::task::JoinHandle<()>);

#[cfg(target_os = "macos")]
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn pump_serve_sim(
    mut requests: Requests,
    mut frames: watch::Receiver<Option<(u64, Vec<u8>)>>,
) -> Option<()> {
    let mut last_seq = 0u64;
    let mut next_at = Instant::now();
    while let Some(reply) = timeout(Duration::from_secs(3), requests.recv())
        .await
        .ok()?
    {
        if reply.is_closed() {
            break;
        }
        sleep_until(next_at).await;
        let next_frame = {
            let current = frames.borrow();
            current
                .as_ref()
                .filter(|(seq, _)| *seq > last_seq)
                .cloned()
        };
        let (seq, bytes) = match next_frame {
            Some(pair) => pair,
            None => match timeout(Duration::from_secs(2), frames.changed()).await {
                Ok(Ok(())) => {
                    let current = frames.borrow_and_update().clone();
                    match current {
                        Some((seq, bytes)) if seq > last_seq => (seq, bytes),
                        _ => {
                            reply.send(Vec::new()).ok()?;
                            continue;
                        }
                    }
                }
                Ok(Err(_)) => break,
                Err(_) => {
                    reply.send(Vec::new()).ok()?;
                    continue;
                }
            },
        };
        last_seq = seq;
        next_at = Instant::now() + SERVE_SIM_MIN_INTERVAL;
        match packet(&bytes) {
            Some(pkt) => reply.send(pkt).ok()?,
            None => reply.send(Vec::new()).ok()?,
        }
    }
    Some(())
}

#[cfg(target_os = "macos")]
async fn record_serve_sim(
    id: &str,
    first: tokio::sync::oneshot::Sender<Vec<u8>>,
    requests: Requests,
) -> Option<()> {
    let session = match serve_sim::start_session(id).await {
        Ok(session) => session,
        Err(err) => {
            eprintln!("[simulators] serve-sim start failed for {id}: {err}");
            return None;
        }
    };
    let _session_guard = SessionGuard {
        udid: session.udid.clone(),
        token: session.token,
    };
    let stream_url = if session.stream_url.contains('?') {
        format!("{}&raw=1", session.stream_url)
    } else {
        format!("{}?raw=1", session.stream_url)
    };
    let client = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .build()
        .ok()?;
    let response = client
        .get(&stream_url)
        .header(reqwest::header::ACCEPT, "application/octet-stream, image/jpeg")
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    first.send(START.to_vec()).ok()?;
    let (tx, rx) = watch::channel::<Option<(u64, Vec<u8>)>>(None);
    let mut byte_stream = response.bytes_stream();
    let reader = tokio::spawn(async move {
        let mut acc = serve_sim::MjpegAccumulator::new(FRAME_LIMIT);
        let mut seq = 0u64;
        while let Some(Ok(chunk)) = byte_stream.next().await {
            for frame in acc.push(&chunk) {
                seq += 1;
                tx.send_replace(Some((seq, frame)));
            }
        }
    });
    let _reader_guard = AbortOnDrop(reader);
    pump_serve_sim(requests, rx).await
}

#[cfg(target_os = "macos")]
pub(super) async fn record(id: &str, mut requests: Requests) -> Option<()> {
    if !controls::ios_id(id) {
        return None;
    }
    let first = requests.recv().await?;
    let tool = std::path::Path::new("/usr/bin/xcrun");
    let inventory = controls::invoke(tool, &["simctl", "list", "devices", "--json"])
        .await
        .ok()?;
    controls::check_ios(&inventory, id).ok()?;
    if serve_sim::is_available() {
        return record_serve_sim(id, first, requests).await;
    }
    let dir = TempDir::new().ok()?;
    let dir_path = dir.0.clone();
    let mut seq: u64 = 0;
    first.send(START.to_vec()).ok()?;
    // invoke() is stdin-null, byte-limited and kill-on-drop, including stop
    // while a capture is blocked. The selected UDID is never substituted.
    pump(requests, || {
        seq += 1;
        let current = seq;
        let path = dir_path.clone();
        async move { capture_frame(tool, id, &path, current).await }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::{mpsc, oneshot};
    const ID: &str = "11111111-2222-4333-8444-555555555555";

    fn jpeg() -> Vec<u8> {
        let mut data = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut data)
            .encode(
                &[0, 43, 128, 210, 61, 32],
                1,
                2,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        data
    }
    #[test]
    fn ios_preview_pins_booted_virtual_udid_and_output_path() {
        assert_eq!(START.len(), 8);
        assert_eq!(
            args(ID, "/tmp/frame.jpg"),
            Some([
                "simctl",
                "io",
                ID,
                "screenshot",
                "--type=jpeg",
                "--display=internal",
                "/tmp/frame.jpg",
            ])
        );
        assert!(args(ID, "-").is_none());
        assert!(args(ID, "").is_none());
        for id in ["booted", "--help", "emulator-5554", "127.0.0.1:1234"] {
            assert!(args(id, "/tmp/frame.jpg").is_none());
        }
        let inventory = serde_json::json!({"devices":{"iOS":[
            {"udid":ID,"name":"Test","state":"Booted"},
            {"udid":"22222222-2222-4333-8444-555555555555","name":"Other","state":"Shutdown"}
        ]}});
        let bytes = serde_json::to_vec(&inventory).unwrap();
        let list = crate::devices::simulators::ios_simulators(&bytes, false).unwrap();
        assert!(list[0].supports_frame_preview);
        assert!(!list[1].supports_frame_preview);
        assert!(controls::check_ios(&bytes, ID).is_ok());
        assert!(controls::check_ios(&bytes, &list[1].id).is_err());
        let target = super::super::Target {
            device: ID.into(),
            transport: None,
            stream: uuid::Uuid::new_v4().to_string(),
        };
        assert_eq!(target.valid(), cfg!(target_os = "macos"));
        assert!(!super::super::Target {
            transport: Some(42),
            ..target
        }
        .valid());
    }
    #[test]
    fn jpeg_header_is_checked_before_bytes_leave_the_host() {
        let mut image = jpeg();
        let frame = packet(&image).unwrap();
        assert_eq!(&frame[..8], &[0, 0, 0, 1, 0, 0, 0, 2]);
        assert_eq!(&frame[8..], image);
        assert!(packet(&[0xff, 0xd8, 0xff, 0xd9]).is_none());
        assert!(packet(&image[..image.len() - 1]).is_none());
        let start = image
            .windows(2)
            .position(|bytes| bytes == [0xff, 0xc0])
            .unwrap();
        image[start + 7..start + 9].copy_from_slice(&4097u16.to_be_bytes());
        assert!(packet(&image).is_none());
        image.resize(FRAME_LIMIT + 1, 0);
        assert!(packet(&image).is_none());
    }
    #[tokio::test(start_paused = true)]
    async fn ios_pulls_only_requested_frames_bounds_the_rate_and_skips_abandoned_reads() {
        let (reads, requests) = mpsc::channel(1);
        let frame = jpeg();
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let check = count.clone();
        let start = Instant::now();
        let worker = tokio::spawn(pump(requests, move || {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            std::future::ready(Ok(frame.clone()))
        }));
        for _ in 0..3 {
            let (reply, result) = oneshot::channel();
            reads.send(reply).await.unwrap();
            assert!(result.await.unwrap().len() > 8);
        }
        assert!(Instant::now() - start >= 2 * RATE);
        let (reply, result) = oneshot::channel();
        drop(result);
        reads.send(reply).await.unwrap();
        assert_eq!(worker.await.unwrap(), Some(()));
        assert_eq!(check.load(std::sync::atomic::Ordering::Relaxed), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn serve_sim_pump_keeps_latest_frame_emits_idle_heartbeat_and_stops() {
        let (reads, requests) = mpsc::channel(1);
        let (tx, rx) = watch::channel::<Option<(u64, Vec<u8>)>>(None);
        let worker = tokio::spawn(pump_serve_sim(requests, rx));

        // Two rapid frames before the viewer pulls: viewer receives the latest one.
        let frame = jpeg();
        tx.send_replace(Some((1, vec![0xff, 0xd8, 0xff, 0xd9])));
        tx.send_replace(Some((2, frame.clone())));
        let (reply, result) = oneshot::channel();
        reads.send(reply).await.unwrap();
        let pkt = result.await.unwrap();
        assert_eq!(&pkt[8..], frame.as_slice());

        // Idle display for > 2s produces an empty heartbeat instead of disconnecting.
        let (reply, result) = oneshot::channel();
        reads.send(reply).await.unwrap();
        tokio::time::advance(Duration::from_secs(2) + Duration::from_millis(100)).await;
        assert_eq!(result.await.unwrap(), Vec::<u8>::new());

        // Dropping the producer ends the stream cleanly on the next pull.
        drop(tx);
        let (reply, result) = oneshot::channel();
        reads.send(reply).await.unwrap();
        assert!(result.await.is_err());
        assert_eq!(worker.await.unwrap(), Some(()));

        // Abandoned viewer stops after 3s.
        let (reads, requests) = mpsc::channel(1);
        let (_tx, rx) = watch::channel::<Option<(u64, Vec<u8>)>>(None);
        let worker = tokio::spawn(pump_serve_sim(requests, rx));
        tokio::time::advance(Duration::from_secs(4)).await;
        assert_eq!(worker.await.unwrap(), None);
        drop(reads);
    }
}
