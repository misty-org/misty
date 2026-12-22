use crate::audio::capture::{FailureSink, Sink};
use crate::audio::{CaptureError, Resampler};
use std::collections::VecDeque;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use wasapi::{
    AudioCaptureClient, AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode,
    WaveFormat,
};


const DEVICE_RATE: usize = 48_000;

pub(crate) struct Running {
    stop: mpsc::Sender<()>,
    worker: thread::JoinHandle<()>,
}

impl Running {
    pub fn stop(self) {
        let _ = self.stop.send(());
        let _ = self.worker.join();
    }
}

pub(crate) fn start(
    sink: Sink,
    failure: FailureSink,
) -> Result<Running, CaptureError> {
    let (stop, stop_rx) = mpsc::channel();
    let (started_tx, started_rx) = mpsc::sync_channel(1);
    let worker = thread::Builder::new()
        .name("misty-wasapi-microphone".into())
        .spawn(move || {
            if let Err(error) = capture_loop(&stop_rx, &started_tx, &sink) {
                if started_tx.try_send(Err(error.clone())).is_err() {
                    failure(error);
                }
            }
        })
        .map_err(|error| CaptureError::Device(error.to_string()))?;
    match started_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(Running { stop, worker }),
        Ok(Err(error)) => {
            let _ = worker.join();
            Err(error)
        }
        Err(_) => {
            let _ = stop.send(());
            let _ = worker.join();
            Err(CaptureError::Device("audio did not start in time".into()))
        }
    }
}

struct Stream {
    client: AudioClient,
    capture: AudioCaptureClient,
    bytes: VecDeque<u8>,
    resampler: Resampler,
}

fn device_error(error: impl std::fmt::Display) -> CaptureError {
    CaptureError::Device(error.to_string())
}

fn open_stream() -> Result<Stream, CaptureError> {
    let device = DeviceEnumerator::new()
        .and_then(|e| e.get_default_device(&Direction::Capture))
        .map_err(|_| CaptureError::Unsupported("A microphone"))?;
    let mut client = device.get_iaudioclient().map_err(device_error)?;
    let format = WaveFormat::new(32, 32, &SampleType::Float, DEVICE_RATE, 1, None);
    let mode = StreamMode::PollingShared {
        autoconvert: true,
        buffer_duration_hns: 200_000,
    };
    client
        .initialize_client(&format, &Direction::Capture, &mode)
        .map_err(device_error)?;
    let capture = client.get_audiocaptureclient().map_err(device_error)?;
    client.start_stream().map_err(device_error)?;
    Ok(Stream {
        client,
        capture,
        bytes: VecDeque::new(),
        resampler: Resampler::new(DEVICE_RATE as u32, 1),
    })
}

const REOPEN_MOST: usize = 4;
const REOPEN_WINDOW: Duration = Duration::from_secs(10);

fn capture_loop(
    stop: &mpsc::Receiver<()>,
    started: &mpsc::SyncSender<Result<(), CaptureError>>,
    sink: &Sink,
) -> Result<(), CaptureError> {
    wasapi::initialize_mta().ok().map_err(device_error)?;
    let result = (|| {
        let mut stream = open_stream()?;
        let _ = started.send(Ok(()));
        let mut floats = Vec::new();
        let mut pcm = Vec::new();
        let mut reopened: Vec<Instant> = Vec::new();
        while stop.try_recv().is_err() {
            if let Err(error) = stream.capture.read_from_device_to_deque(&mut stream.bytes) {
                let now = Instant::now();
                reopened.retain(|at| now.duration_since(*at) < REOPEN_WINDOW);
                if reopened.len() >= REOPEN_MOST {
                    return Err(device_error(error));
                }
                reopened.push(now);
                let _ = stream.client.stop_stream();
                thread::sleep(Duration::from_millis(200));
                stream = open_stream()?;
                continue;
            }
            let whole = stream.bytes.len() / 4 * 4;
            floats.clear();
            floats.extend(
                stream
                    .bytes
                    .drain(..whole)
                    .collect::<Vec<u8>>()
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            );
            stream.resampler.push_f32(&floats, &mut pcm);
            if !pcm.is_empty() {
                sink(&pcm);
                pcm.clear();
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = stream.client.stop_stream();
        Ok(())
    })();
    wasapi::deinitialize();
    result
}
