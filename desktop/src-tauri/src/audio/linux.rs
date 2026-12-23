//! The microphone through the sound tools a Linux desktop comes with: PulseAudio's, which PipeWire answers too,
//! and then ALSA's.

use crate::audio::capture::{FailureSink, Sink};
use crate::audio::{CaptureError, SAMPLE_RATE};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

pub(crate) struct Running {
    recorder: Child,
    stopping: Arc<AtomicBool>,
    reader: Option<thread::JoinHandle<()>>,
}

impl Running {
    pub fn stop(self) {}
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        let _ = self.recorder.kill();
        let _ = self.recorder.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn recorders() -> [Command; 2] {
    let mut pulse = Command::new("parec");
    pulse
        .args(["--raw", "--format=s16le", "--channels=1"])
        .args(["--latency-msec=20", "--client-name=Misty"])
        .arg(format!("--rate={SAMPLE_RATE}"));
    let mut alsa = Command::new("arecord");
    alsa.args(["-q", "-t", "raw", "-f", "S16_LE", "-c", "1", "-r"])
        .arg(SAMPLE_RATE.to_string());
    [pulse, alsa]
}

pub(crate) fn start(sink: Sink, failure: FailureSink) -> Result<Running, CaptureError> {
    let mut last =
        CaptureError::Unsupported("Recording without PulseAudio, PipeWire or ALSA's tools");
    for recorder in recorders() {
        match record(recorder, sink.clone(), failure.clone()) {
            Ok(running) => return Ok(running),
            Err(Some(error)) => last = error,
            Err(None) => {}
        }
    }
    Err(last)
}

/// Starts one recorder and waits for its first sound. `None` when it isn't installed.
fn record(
    mut command: Command,
    sink: Sink,
    failure: FailureSink,
) -> Result<Running, Option<CaptureError>> {
    let mut recorder = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| None)?;
    let Some(mut sound) = recorder.stdout.take() else {
        let _ = recorder.kill();
        let _ = recorder.wait();
        return Err(None);
    };
    let stopping = Arc::new(AtomicBool::new(false));
    let (started, first_sound) = mpsc::sync_channel(1);
    let stopped = stopping.clone();
    let reader = thread::Builder::new()
        .name("misty-linux-microphone".into())
        .spawn(move || {
            let mut bytes = [0u8; 4096];
            let mut kept = 0;
            let mut heard = false;
            loop {
                let read = match sound.read(&mut bytes[kept..]) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => read,
                };
                let length = kept + read;
                let whole = length / 2 * 2;
                let samples: Vec<i16> = bytes[..whole]
                    .chunks_exact(2)
                    .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                    .collect();
                bytes.copy_within(whole..length, 0);
                kept = length - whole;
                if !heard {
                    heard = true;
                    let _ = started.try_send(());
                }
                sink(&samples);
            }
            if heard && !stopped.load(Ordering::SeqCst) {
                failure(CaptureError::Device("the recorder quit".into()));
            }
        })
        .ok();
    let running = Running {
        recorder,
        stopping,
        reader,
    };
    first_sound
        .recv_timeout(Duration::from_secs(5))
        .map(|()| running)
        .map_err(|_| {
            Some(CaptureError::Device(
                "no sound came from the microphone".into(),
            ))
        })
}
